#!/usr/bin/env python3
"""Exercise synthetic Cargo upgrades on hash-bound public declarations.

No project code or package manager runs. Release numbers and checksums are
synthetic, and are not evidence that these releases exist in a registry.
"""
import argparse
import base64
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory
import tomllib

from compare import load, require
from groups_oracle import verify
from public_cargo_locks import INVENTORY, REGISTRY, audit
from public_corpus import read_files

MAX_APPROVALS = 256
PROBE = """
import {readFileSync} from 'node:fs';
import {GlobalConfig} from './lib/config/global.ts';
import {extractPackageFile} from './lib/modules/manager/cargo/extract.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
GlobalConfig.set({localDir:process.env.HOME});
const {manifest,targets}=JSON.parse(readFileSync(0,'utf8'));
const packageFile='Cargo.toml';
let content=manifest;
for (const [name,version] of Object.entries(targets)) {
  const extracted=await extractPackageFile(content,packageFile);
  const index=extracted.deps.findIndex(d=>d.depName===name && d.datasource==='crate');
  if(index<0) throw Error('missing declaration');
  const dep=extracted.deps[index];
  const upgrade={...dep,depIndex:index,manager:'cargo',packageFile,newValue:version,
    newVersion:version,updateType:'patch'};
  content=await doAutoReplace(upgrade,content,false);
  if(!content) throw Error('missing edit');
}
console.log(JSON.stringify({content}));
"""


def reference(root, manifest, targets):
    verify(root)
    with TemporaryDirectory() as temp:
        path = Path(temp, "Cargo.toml")
        path.write_bytes(manifest.encode())
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", "--allow-fs-read=" + temp,
             "--allow-fs-write=" + temp, "--input-type=module", "-e", PROBE],
            input=json.dumps(dict(manifest=manifest, targets=targets)).encode(),
            cwd=root, capture_output=True, check=True, timeout=180,
            env={"HOME": temp, "PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"})
        require(load(result.stdout)["content"].encode() == path.read_bytes())
        return path.read_bytes().decode()


def approval(record, version, *, features=()):
    name = record["name"]
    deps = record.get("dependencies", [])
    body = f'[package]\nname = "{name}"\nversion = "{version}"\n'
    body += '[package.metadata.fixture]\nresolved = ' + json.dumps(deps) + '\n'
    if features:
        body += "[features]\n" + "".join(f"{json.dumps(key)} = []\n" for key in features)
    stream = io.BytesIO()
    with tarfile.open(fileobj=stream, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        member = tarfile.TarInfo(f"{name}-{version}/Cargo.toml")
        member.size = len(body.encode())
        tar.addfile(member, io.BytesIO(body.encode()))
    data = gzip.compress(stream.getvalue(), mtime=0)
    return dict(package=name, version=version, previous_checksum=record["checksum"],
                checksum=hashlib.sha256(data).hexdigest(), resolved_dependencies=deps,
                yanked=False, crate_base64=base64.b64encode(data).decode())


def proposal(files):
    targets = {"rustix": "1.1.8", "signal-hook": "0.4.8"}
    entries = tomllib.loads(files["Cargo.lock"])["package"]
    manifest, lock = files["Cargo.toml"], files["Cargo.lock"]
    trusted = []
    for name, version in targets.items():
        record, = [item for item in entries if item["name"] == name]
        row = approval(record, version)
        trusted.append(row)
        old = '"' + record["version"] + '"'
        require(manifest.count(old) == lock.count(old) == lock.count(record["checksum"]) == 1)
        manifest = manifest.replace(old, '"' + version + '"')
        lock = lock.replace(old, '"' + version + '"').replace(record["checksum"], row["checksum"])
    return targets, trusted, {"Cargo.toml": manifest, "Cargo.lock": lock}


def check_proposal(binary, case, output):
    proc = subprocess.run([binary, "verify-cargo-update", case["group"]["name"], case["revision"]],
                          input=json.dumps(case).encode(), env={}, capture_output=True, timeout=30)
    if output is None:
        require(proc.returncode == 1 and not proc.stdout)
        require(proc.stderr == b"renovo: invalid or unsupported Cargo graph\n")
    else:
        require(proc.returncode == 0 and not proc.stderr and load(proc.stdout) == output)


def synthetic_batch(count):
    """Render the two snapshots independently with alternating version length changes."""
    require(type(count) is int and 1 <= count <= MAX_APPROVALS + 1)
    names = [f"demo-{i:03}" for i in range(count)]
    package = 'name = "demo"\nversion = "1.0.0"\n'
    manifest = "[package]\n" + package + "\n[dependencies]\n"
    lock = "version = 4\n\n[[package]]\n" + package + "dependencies = " + json.dumps(names) + "\n"
    before = {"Cargo.toml": manifest, "Cargo.lock": lock}
    after = before.copy()
    updates, trusted = [], []
    for i, name in enumerate(names):
        old, new = ("1.0.0", "1.0.100") if i % 2 else ("0.100.0", "1.0.0")
        digest = hashlib.sha256(name.encode()).hexdigest()
        row = approval(dict(name=name, checksum=digest), new)
        trusted.append(row)
        updates.append(dict(dep=dict(file="Cargo.toml", manager="cargo", datasource="crate",
                                     name=name, current=old), next=new))
        for files, version, checksum in ((before, old, digest), (after, new, row["checksum"])):
            files["Cargo.toml"] += f'{name} = "{version}"\n'
            files["Cargo.lock"] += (f'\n[[package]]\nname = "{name}"\nversion = "{version}"\n'
                                    f'source = "{REGISTRY}"\nchecksum = "{checksum}"\n')
    request = dict(revision="a" * 40, files=before, trusted=trusted,
                   group=dict(name="batch", updates=updates[::-1]))
    return request, after


def check_batch_limit(binary):
    for count in (MAX_APPROVALS, MAX_APPROVALS + 1):
        case, expected = synthetic_batch(count)
        check_proposal(binary, case, expected if count == MAX_APPROVALS else None)


def check_order(binary, request, expected):
    """Only the order within a resolved dependency list binds a receipt."""
    group, trusted = request["group"], request["trusted"]
    updates = group["updates"]
    require(len(updates) == len(trusted) == 2)

    for reverse_updates, reverse_receipts in ((True, False), (False, True), (True, True)):
        batch = dict(group, updates=updates[::-1] if reverse_updates else updates)
        case = dict(request, group=batch, trusted=trusted[::-1] if reverse_receipts else trusted)
        check_proposal(binary, case, expected)
    for index, row in enumerate(trusted):
        deps = row["resolved_dependencies"]
        require(deps[::-1] != deps)
        altered = trusted.copy()
        altered[index] = dict(row, resolved_dependencies=deps[::-1])
        check_proposal(binary, dict(request, trusted=altered), None)

    # Deliberately repeat literals outside of their spans, including before
    # the first edit. These synthetic files never reach the branch command.
    marker = f'# café "1.1.7" "0.4.7" "{trusted[0]["previous_checksum"]}"\r\n'

    def annotated(files):
        return {path: marker + text + "\n" + marker for path, text in files.items()}

    check_proposal(binary, dict(request, files=annotated(request["files"])), annotated(expected))


def disposable_branch(binary, request, expected, *, workspace=False, object_format="sha1"):
    # Write only the fixed fixture paths. Never derive a destination from
    # an arbitrary entry in a reviewed snapshot.
    paths = {"Cargo.toml", "Cargo.lock"}
    require(set(expected) == paths and object_format in ("sha1", "sha256"))
    member = "apps/b/Cargo.toml"
    if workspace:
        paths.update({"apps/a/Cargo.toml", member})
    require(set(request["files"]) == paths)
    tracked = dict(request["files"])
    if workspace:
        tracked["apps/docs/README.md"] = "excluded\n"
    group = request["group"]["name"]
    with TemporaryDirectory() as scratch:
        env = {"PATH": os.environ["PATH"], "HOME": scratch, "GIT_CONFIG_NOSYSTEM": "1",
               "GIT_CONFIG_GLOBAL": os.devnull}

        def run(*args, data=None):
            proc = subprocess.run(args, cwd=scratch, env=env, check=True, timeout=30,
                                  capture_output=True, input=json.dumps(data).encode() if data else b"")
            return proc.stdout

        def baseline(files):
            for name, contents in files.items():
                target = Path(scratch, name)
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(contents.encode())
            run("git", "add", "--", *sorted(files))
            run("git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                "commit", "-qm", "reviewed snapshot")
            return run("git", "rev-parse", "HEAD").decode().strip()

        run("git", "init", "-q", "-b", "main", "--object-format=" + object_format)
        if workspace:
            # The approvals still bind the submitted files, but the tracked
            # non-default member differs. Reject before creating any branch.
            stale = baseline({**tracked, member: tracked[member] + "# drift\n"})
            refs = run("git", "show-ref")
            held = subprocess.run((binary, "branch-cargo-update", group, stale),
                                  input=json.dumps(dict(request, revision=stale)).encode(),
                                  cwd=scratch, env=env, timeout=30, capture_output=True)
            require(held.returncode == 1 and not held.stdout
                    and held.stderr == b"renovo: Cargo graph publication failed\n")
            require(run("git", "show-ref") == refs and run("git", "status", "--porcelain") == b"")
        base = baseline(tracked)
        data = dict(request, revision=base)
        commit = None
        for first in (True, False):
            result = load(run(binary, "branch-cargo-update", group, base, data=data))
            require(result["created"] is first)
            if first:
                commit = result["commit"]
            require(commit == result["commit"])
            tree = run("git", "rev-parse", commit + "^{tree}").decode().strip()
            require(result["branch"] == f"renovo/{base}/{tree}")
            require(run("git", "rev-parse", "--verify", "refs/heads/" + result["branch"]).decode().strip() == commit)
            require(run("git", "show-ref").decode().splitlines() ==
                    [f"{base} refs/heads/main", f"{commit} refs/heads/" + result["branch"]])
        require(run("git", "rev-list", "--parents", "-n", "1", commit).decode().split() == [commit, base])
        require(run("git", "diff-tree", "--no-commit-id", "--name-only", "-r", commit)
                .decode().splitlines() == sorted(expected))
        require(run("git", "ls-tree", "-r", "--name-only", commit).decode().splitlines() == sorted(tracked))
        require(run("git", "rev-parse", "HEAD").decode().strip() == base)
        require(run("git", "status", "--porcelain") == b"")
        for path, content in {**tracked, **expected}.items():
            require(run("git", "show", commit + ":" + path) == content.encode())


def replay(binary, snapshots, root):
    def run(args, data):
        result = subprocess.run([binary, *args], input=json.dumps(data).encode(), capture_output=True,
                                env={}, timeout=30, check=True)
        require(not result.stderr)
        return load(result.stdout)

    inventory = load(INVENTORY.read_bytes())
    for repo in ("remelt", "lunox"):
        checks = inventory[repo]["files"]
        files = read_files(snapshots / repo, {path: checks[path] for path in ("Cargo.toml", "Cargo.lock")})
        _, expected = audit(files)
        lock = tomllib.loads(files["Cargo.lock"])
        edges = sum(len(p.get("dependencies", [])) for p in lock["package"])
        report = run(["verify-cargo-graph"], dict(schema=1, manifest=files["Cargo.toml"], lock=files["Cargo.lock"]))
        require(report == dict(expected, schema=1, edges=edges))
    targets, trusted, proposal_files = proposal(files)
    snapshot = dict(files=files, config='{"groupName":"trial"}',
                    releases={"crate:" + name: [version] for name, version in targets.items()})
    plan = run(["plan"], snapshot)
    group, = plan["groups"]
    job, = group["jobs"]
    require(not plan["warnings"] and group["name"] == "trial" and job["manager"] == "cargo")
    # The inventory pins file hashes, so use an explicit synthetic snapshot
    # identity for this in-memory review. It cannot be used to publish a ref.
    base = hashlib.sha256(json.dumps(checks, sort_keys=True).encode()).hexdigest()
    request = dict(files=files, revision=base, trusted=trusted, group=dict(name="trial", updates=job["updates"]))
    actual = run(["verify-cargo-update", "trial", base], request)
    require(actual == proposal_files)
    check_order(binary, request, proposal_files)
    check_batch_limit(binary)
    disposable_branch(binary, request, proposal_files)
    _, after = audit(actual)
    require(after == expected)
    again = run(["plan"], dict(snapshot, files=actual))
    require(again["dependencies"] == len(targets) and not again["groups"] and not again["warnings"])
    if root:
        require(reference(root, files["Cargo.toml"], targets) == actual["Cargo.toml"])
    return dict(graphs=2, local_commits=1, idempotent_retries=1, updates=len(targets), unchanged_edges=edges,
                direct=after["direct"], transitive=after["transitive"], upstream_manifest_checked=bool(root))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("snapshots", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--root", type=Path, help="pinned Renovate checkout")
    parser.add_argument("--check-versioning", action="store_true",
                        help="also compare frozen literal bumps using the pinned Cargo versioning API")
    args = parser.parse_args()
    if args.check_versioning and args.root is None:
        parser.error("--check-versioning requires --root")
    try:
        binary = args.binary.resolve(strict=True)
        report = replay(binary, args.snapshots, args.root)
        if args.check_versioning:
            from cargo_versioning_oracle import run as compare_versioning

            report["versioning"] = compare_versioning(args.root, args.snapshots, binary)
        print(json.dumps(report))
    except (ValueError, KeyError, OSError, TypeError, RuntimeError, subprocess.SubprocessError, tarfile.TarError):
        sys.exit("Cargo graph replay failed")


if __name__ == "__main__":
    main()
