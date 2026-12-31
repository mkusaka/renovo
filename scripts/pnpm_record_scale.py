"""Measure complete shared pnpm leaf proposals at the reviewed owner limit."""
import argparse
import hashlib
import json
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile

from compare import load, require
from pnpm_oracle import archive, integrity, path

MEMBERS = 64
NAMES = ("fixture-a", "fixture-b", "fixture-c", "fixture-d")
OLD, ALT, NEW = ("1.0.0", "1.0.2", "1.1.0")
LOCK = "pnpm-lock.yaml"
ROSTER = "pnpm-workspace.yaml"
BASE = "a" * 40
COMMAND = ("verify-pnpm-workspace", "record-scale", BASE)
LIMIT = 8 * 1024 * 1024


def fixture(divergent, members=MEMBERS):
    require(type(divergent) is bool and type(members) is int and 2 <= members <= MEMBERS
            and members % 2 == 0 and members * len(NAMES) <= 256)
    directories = [f"apps/member-{i:02d}" for i in range(members)]
    original = {directory: ALT if divergent and i % 2 else OLD
                for i, directory in enumerate(directories)}
    final = {directory: NEW if pin == OLD else pin for directory, pin in original.items()}
    blobs = {(name, version): archive(name, version)
             for name in NAMES for version in (OLD, ALT, NEW)}

    def lock(versions):
        rows = ["lockfileVersion: '9.0'\n\nsettings:\n  autoInstallPeers: true\n"
                "  excludeLinksFromLockfile: false\n\nimporters:\n"]
        for directory, version in sorted(versions.items()):
            rows.append(f"\n  {directory}:\n    dependencies:\n")
            for name in NAMES:
                rows.append(f"      {name}:\n        specifier: {version}\n        version: {version}\n")
        records = sorted((name, version) for name in NAMES for version in set(versions.values()))
        rows.append("\npackages:\n")
        for name, version in records:
            rows.append(f"\n  {name}@{version}:\n    resolution: {{integrity: {integrity(blobs[name,version])}}}\n")
        rows.append("\nsnapshots:\n")
        for name, version in records:
            rows.append(f"\n  {name}@{version}: {{}}\n")
        return "".join(rows)

    def manifest(directory, version):
        return json.dumps(dict(name=directory.rsplit("/", 1)[1], private=True, version=OLD,
                               dependencies={name: version for name in NAMES}), separators=(",", ":"))

    files = {ROSTER: "packages:\n" + "".join(f"  - {directory}\n" for directory in directories),
             LOCK: lock(original)}
    patch = {LOCK: lock(final)}
    updates, receipts, archives = [], [], []
    for directory, version in original.items():
        file = directory + "/package.json"
        files[file] = manifest(directory, version)
        if version != OLD:
            continue
        patch[file] = manifest(directory, NEW)
        for name in NAMES:
            dep = dict(manager="npm", datasource="npm", file=file, name=name, current=OLD)
            updates.append(dict(dep=dep, next=NEW))
            receipts.append(dict(manager="npm", file=file, package=name, version=NEW,
                                 resolved="https://registry.npmjs.org" + path(name, NEW),
                                 integrity=integrity(blobs[name,NEW])))
    import base64
    for name in NAMES:
        archives.append(dict(package=name, tgz_base64=base64.b64encode(blobs[name,NEW]).decode()))
    request = dict(files=files, revision=BASE, group=dict(name="record-scale", updates=updates),
                   trusted=receipts, archives=archives)
    return request, patch


def sample(binary, stream, expected):
    stream.seek(0)
    with tempfile.TemporaryFile() as output, tempfile.TemporaryFile() as errors:
        descriptors = output.fileno(), errors.fileno()
        result = subprocess.run(
            [sys.executable, "-I", "-S", "-B", str(Path(__file__).with_name("benchmark.py")),
             "--rejection-usage", *map(str, descriptors), str(binary), *COMMAND],
            env={}, stdin=stream, pass_fds=descriptors, capture_output=True, check=True, timeout=130)
        status, peak, elapsed, control = map(int, result.stdout.split())
        require(not result.stderr and peak > 0 and elapsed > 0 and control > 0)
        errors.seek(0)
        if expected is None:
            require(status == 1 and output.tell() == 0
                    and errors.read(128) == b"renovo: invalid pnpm workspace transaction\n")
            return None
        require(status == 0 and errors.read(1) == b"" and output.tell() <= LIMIT)
        output.seek(0)
        raw = output.read(LIMIT + 1)
        require(len(raw) <= LIMIT and load(raw) == expected)
        return dict(peak_rss_kib=peak, wall_ms=elapsed / 1e6,
                    launch_control_kib=control, digest=hashlib.sha256(raw).hexdigest())


def summarize(rows):
    digest = rows[0]["digest"]
    require(all(row["digest"] == digest for row in rows))
    return dict(output_sha256=digest,
                peak_rss_kib=max(row["peak_rss_kib"] for row in rows),
                launch_control_kib=max(row["launch_control_kib"] for row in rows),
                first_ms=round(rows[0]["wall_ms"], 3),
                median_ms=round(statistics.median(row["wall_ms"] for row in rows[1:]),3),
                slowest_ms=round(max(row["wall_ms"] for row in rows[1:]),3))


def measure(candidate, baseline, runs, *, verify_only=False):
    reports = {}
    for divergent in (False, True):
        request, expected = fixture(divergent)
        data = json.dumps(request,separators=(",",":")).encode()
        with tempfile.TemporaryFile() as stream:
            stream.write(data)
            stream.flush()
            targets = [("candidate",candidate)]
            if baseline and not divergent:
                targets.append(("baseline",baseline))
            held = None
            if baseline and divergent:
                held = sample(baseline,stream,None) is None
            rows = {name:[] for name,_ in targets}
            for i in range(1 if verify_only else runs+1):
                for name,binary in (reversed(targets) if i % 2 else targets):
                    rows[name].append(sample(binary,stream,expected))
            digests = {values[0]["digest"] for values in rows.values()}
            require(len(digests)==1)
            result = dict(members=MEMBERS, declarations=MEMBERS*len(NAMES),
                          updates=len(request["group"]["updates"]),
                          changed_files=len(expected), input_sha256=hashlib.sha256(data).hexdigest())
            if verify_only:
                result["verified_output_sha256"]=digests.pop()
            else:
                result.update({name:summarize(values) for name,values in rows.items()})
            if held is not None:
                result["baseline_held"]=held
            reports["divergent" if divergent else "same_version"]=result
    return reports


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary",type=Path,required=True)
    parser.add_argument("--baseline",type=Path)
    parser.add_argument("--runs",type=int,default=5)
    parser.add_argument("--verify-only",action="store_true")
    args=parser.parse_args()
    if sys.platform!="linux" or not 1<=args.runs<=20:
        parser.error("Linux and 1–20 repeated runs are required")
    try:
        candidate=args.binary.resolve(strict=True)
        baseline=args.baseline.resolve(strict=True) if args.baseline else None
        print(json.dumps(measure(candidate,baseline,args.runs,verify_only=args.verify_only),sort_keys=True))
    except (ValueError,OSError,TypeError,KeyError,subprocess.SubprocessError):
        parser.exit(1,"pnpm record scale check failed\n")


if __name__=="__main__":
    main()
