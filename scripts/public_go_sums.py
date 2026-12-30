"""Offline go.sum row coverage for the three reviewed public Go snapshots.

Both h1 entries cover a module zip and its go.mod. Presence and hash shape do
not verify artifact contents, module provenance or a checksum database proof.
Only the literal require syntax found in this corpus is accepted.
"""
import argparse
import base64
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from public_corpus import read_files

INVENTORY = Path(__file__).resolve().parents[1] / "fixtures/public-corpus.json"
EXPECTED = {
    "gtok": (5, 5, 0, 15),
    "modi": (22, 22, 0, 140),
    "trending": (15, 14, 1, 467),
}
PAIR = re.compile(r"([A-Za-z0-9/_.~-]+)\s+(v[0-9]+\.[0-9]+\.[0-9]+[-+.0-9A-Za-z]*)")


def requirements(text):
    pins = {}
    inside = False
    for line in text.splitlines():
        code = line.partition("//")[0].strip()
        if not code:
            continue
        if not inside and code.startswith(("module ", "go ", "toolchain ")):
            continue
        if not inside and code == "require (":
            inside = True
            continue
        if inside and code == ")":
            inside = False
            continue
        if not inside and not code.startswith("require "):
            raise ValueError("unsupported Go directive")
        match = PAIR.fullmatch(code if inside else code.removeprefix("require ").strip())
        if not match or match[1] in pins:
            raise ValueError("invalid module requirement")
        pins[match[1]] = match[2]
    if inside or not pins:
        raise ValueError("missing or incomplete requirements")
    return pins


def coverage(manifest, checksums):
    pins = requirements(manifest)
    seen = set()
    for line in checksums.splitlines():
        fields = line.split()
        if len(fields) != 3:
            raise ValueError("invalid checksum row")
        module, version, digest = fields
        key = (module, version)
        if (key in seen or not PAIR.fullmatch(module + " " + version.removesuffix("/go.mod"))
                or not digest.startswith("h1:")):
            raise ValueError("invalid or duplicate checksum identity")
        raw = base64.b64decode(digest[3:], validate=True)
        if len(raw) != 32 or base64.b64encode(raw).decode() != digest[3:]:
            raise ValueError("invalid h1 encoding")
        seen.add(key)
    result = dict(requirements=len(pins), both=0, go_mod_only=0, zip_only=0, missing=0,
                  checksum_rows=len(seen))
    for module, version in pins.items():
        has_zip = (module, version) in seen
        has_mod = (module, version + "/go.mod") in seen
        kind = (("missing", "go_mod_only"), ("zip_only", "both"))[has_zip][has_mod]
        result[kind] += 1
    return result


def controls(manifest, checksums):
    """Remove only exact required rows. Historical versions must not fill gaps."""
    pins = requirements(manifest)
    lines = checksums.splitlines(keepends=True)
    for keep in ("zip", "go.mod", None):
        retained = []
        for line in lines:
            module, version, _ = line.split()
            kind = "go.mod" if version.endswith("/go.mod") else "zip"
            if kind == keep or pins.get(module) != version.removesuffix("/go.mod"):
                retained.append(line)
        changed = "".join(retained)
        yield changed, dict(schema=1, complete=False, **coverage(manifest, changed))
    # Separate malformed digest encoding from a duplicate identity.
    yield checksums.rstrip("\n") + "\n" + lines[0], None
    yield checksums.replace("h1:", "h1:!", 1), None


def check_native(binary, work, manifest, checksums, expected):
    payload = dict(schema=1, manifest=manifest, lock=checksums)
    proc = subprocess.run([binary, "inspect-go-sums"], input=json.dumps(payload).encode(),
                          cwd=work, env={}, capture_output=True, timeout=30)
    if expected is None:
        if (proc.returncode != 1 or proc.stdout
                or proc.stderr != b"renovo: invalid or unsupported Go checksum evidence\n"):
            raise ValueError("invalid Go checksum evidence was not rejected cleanly")
    elif proc.returncode or proc.stderr or json.loads(proc.stdout) != expected:
        raise ValueError("native Go checksum coverage drift")


def replay(root, binary=None):
    inventory = json.loads(INVENTORY.read_bytes())
    results = {}
    for project, (total, both, mod_only, rows) in EXPECTED.items():
        directory = root / project
        filenames = ("go.mod", "go.sum")
        if directory.is_symlink() or any((directory / name).is_symlink()
                                         or not (directory / name).is_file() for name in filenames):
            raise ValueError("expected regular staged files")
        pinned = {name: inventory[project]["files"][name] for name in filenames}
        files = read_files(directory, pinned)
        observed = coverage(files["go.mod"], files["go.sum"])
        if observed != dict(requirements=total, both=both, go_mod_only=mod_only,
                            missing=0, zip_only=0, checksum_rows=rows):
            raise ValueError("coverage drift")
        if binary is not None:
            cli = binary.resolve(strict=True)
            with tempfile.TemporaryDirectory() as work:
                expected = dict(schema=1, complete=both == total, **observed)
                check_native(cli, work, files["go.mod"], files["go.sum"], expected)
                for changed, report in controls(files["go.mod"], files["go.sum"]):
                    check_native(cli, work, files["go.mod"], changed, report)
        results[project] = observed
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--reference", type=Path, help="also compare Go version pins with pinned Renovate")
    args = parser.parse_args()
    if args.reference is not None and args.binary is None:
        parser.error("--reference requires --binary")
    try:
        report = replay(args.root, args.binary)
        if args.reference is not None:
            from go_versioning_oracle import run as compare_versioning

            report["versioning"] = compare_versioning(args.reference.resolve(strict=True), args.root,
                                                      args.binary.resolve(strict=True))
        print(json.dumps(report, sort_keys=True))
    except (OSError, ValueError, TypeError, KeyError, RuntimeError, subprocess.SubprocessError):
        sys.exit("Go checksum coverage verification failed")


if __name__ == "__main__":
    main()

