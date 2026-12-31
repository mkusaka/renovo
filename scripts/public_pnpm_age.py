"""Opt in to the pinned Codex v9 importer comparison and a reduced Prettier replay.

The original snapshot is a native hold. The reduced replay keeps the real
Prettier declarations, resolved labels and lock records in a minimal graph.
Release candidates and publication times are synthetic in both comparisons.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory

from age_migration_oracle import call
from compare import load, normalize, require
from groups_oracle import verify
from stage_public import LIMIT, stage


REVISION = "78400f74817c2088c741a908b7b4102ef6671c67"
LOCK = "pnpm-lock.yaml"
MARKER = "pnpm-workspace.yaml"
ROOT = "package.json"
SDK = "sdk/typescript/package.json"
MEMBERS = ("codex-cli", "codex-rs/responses-api-proxy/npm", "sdk/typescript")
DIGESTS = {
    LOCK: "4f12474a0bddc480d8befd45c457bcb1cc5e35dd66b7e778ee6ccff1fccf22af",
    MARKER: "b48ee5db916f4fefeaf138aaca9eb019e1d6a84976d3315086cbe9312683a7ca",
    ROOT: "0ae96f8cfed3686b74bd3dad234cf5d610ecc2c42e36458dbe44ebc0ccc8c9b4",
    "codex-cli/package.json": "40909fd0a5b9678dc40dca40e19880dea2edf3ef028eafee2ab9ebad516d1dce",
    "codex-rs/responses-api-proxy/npm/package.json": "d5f935f672ce56ae7e07308dcc258737e8392f371aab9ed872d5da1699ffd76b",
    SDK: "f91a9ecc73897f4c67afefb8f5e57b84bc77e766d8d621887dd2f9f35799aebc",
}
SPECS = {ROOT: "^3.5.3", SDK: "^3.6.2"}
PINS = {ROOT: "3.5.3", SDK: "3.6.2"}
CANDIDATE = "3.6.3"
NOW = 1_700_000_000
REGISTRY_KEY = "npm:prettier"
RULES = [{"matchPackageNames": ["prettier"], "matchCurrentAge": ">= 1 day", "groupName": "aged"}]
HISTORY = [
    {PINS[ROOT]: NOW - left, PINS[SDK]: NOW - right}
    for left, right in ((86400, 86399), (86399, 86400), (86400, 86400), (86399, 86399))
]

PROBE = """
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import {GlobalConfig} from './lib/config/global.ts';
import {getLockedVersions} from './lib/modules/manager/npm/extract/post/locked-versions.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
const {directory,specs,now,history,rules}=JSON.parse(readFileSync(0,'utf8'));
GlobalConfig.set({localDir:directory});
mock.timers.enable({apis:['Date'],now:now*1000});
const files=Object.entries(specs).map(([packageFile,currentValue])=>({
  packageFile,managerData:{pnpmLockFile:'pnpm-lock.yaml'},
  deps:[{depName:'prettier',packageName:'prettier',depType:'devDependencies',
         currentValue,datasource:'npm'}]
}));
await getLockedVersions(files);
const groups=[];
for (const published of history) {
  const row={};
  for(const {packageFile,deps:[dep]} of files) {
    const currentVersionTimestamp=new Date(published[dep.lockedVersion]*1000).toISOString();
    const resolved=await applyPackageRules({...dep,manager:'npm',packageFile,
      currentVersionTimestamp,groupName:'recent',packageRules:rules});
    row[packageFile]=resolved.groupName;
  }
  groups.push(row);
}
console.log(JSON.stringify({groups,pins:Object.fromEntries(
  files.map(f=>[f.packageFile,f.deps[0].lockedVersion]))}));
"""


def inputs():
    base = f"https://raw.githubusercontent.com/mkusaka/codex/{REVISION}"
    return {Path(path): (f"{base}/{path}", digest) for path, digest in DIGESTS.items()}


def read_snapshot(root):
    files = {}
    for path, digest in DIGESTS.items():
        with (root / path).open("rb") as source:
            data = source.read(LIMIT + 1)
        require(len(data) <= LIMIT and hashlib.sha256(data).hexdigest() == digest)
        files[path] = data.decode("utf-8")
    return files


def specs(files):
    declared = {path: load(files[path])["devDependencies"]["prettier"] for path in SPECS}
    require(declared == SPECS)
    return declared


def blocks(section):
    result = {}
    for chunk in re.split(r"(?m)(?=^  \S)", section):
        if not chunk.strip():
            continue
        block = chunk.rstrip("\n")
        header = block.split("\n", 1)[0]
        require(header.startswith("  ") and header not in result)
        result[header] = block
    return result


def project(files):
    """Keep just the real two Prettier edges and the four importer paths."""
    declarations = specs(files)
    workspace, _, _ = files[MARKER].partition("\n\n")
    require(workspace.splitlines() == ["packages:", *(f"  - {member}" for member in MEMBERS)])
    lock = files[LOCK]
    header, imports_text = lock.split("\n\nimporters:\n\n", 1)
    settings, _ = header.split("\n\noverrides:\n", 1)
    imports_text, packages_text = imports_text.split("\n\npackages:\n\n", 1)
    packages_text, snapshots_text = packages_text.split("\n\nsnapshots:\n\n", 1)
    importers, packages, snapshots = map(blocks, (imports_text, packages_text, snapshots_text))
    require(len(importers) == len(MEMBERS) + 1)
    result = {MARKER: workspace + "\n"}
    selected_importers = []
    for directory in (".", *MEMBERS):
        path = ROOT if directory == "." else directory + "/package.json"
        raw = load(files[path])
        manifest = {"name": raw["name"]}
        if path in declarations:
            parent = f"  {directory}:"
            edge = (f"      prettier:\n        specifier: {declarations[path]}\n"
                    f"        version: {PINS[path]}")
            require(importers[parent].split("\n").count("    devDependencies:") == 1)
            require("\n" + edge + "\n" in importers[parent] + "\n")
            manifest["devDependencies"] = {"prettier": declarations[path]}
            selected_importers.append(f"{parent}\n    devDependencies:\n{edge}")
        else:
            empty = f"  {directory}: {{}}"
            require(importers[empty] == empty)
            selected_importers.append(empty)
        result[path] = json.dumps(manifest)
    names = [f"prettier@{pin}" for pin in sorted(set(PINS.values()))]
    selected_packages = [packages[f"  {name}:"] for name in names]
    selected_snapshots = [snapshots[f"  {name}: {{}}"] for name in names]
    require(all("\n" not in row for row in selected_snapshots))
    result[LOCK] = "\n\n".join([
        settings, "importers:", *selected_importers, "packages:", *selected_packages,
        "snapshots:", *selected_snapshots,
    ]) + "\n"
    return result


def capture(root, files):
    with TemporaryDirectory() as directory:
        (Path(directory) / LOCK).write_bytes(files[LOCK].encode("utf-8"))
        payload = dict(directory=directory, specs=specs(files), now=NOW, history=HISTORY, rules=RULES)
        output = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", "--allow-fs-read=" + directory,
             "--input-type=module", "-e", PROBE], cwd=root, input=json.dumps(payload).encode(),
            env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            capture_output=True, check=True, timeout=120)
    report = load(output.stdout)
    require(report["pins"] == PINS)
    expected = [{path: "aged" if NOW - row[pin] >= 86400 else "recent"
                 for path, pin in PINS.items()} for row in HISTORY]
    require(report["groups"] == expected)
    return report


def request(files, published):
    config = dict(rangeStrategy="bump", groupName="recent", packageRules=RULES)
    return dict(files=files, config=json.dumps(config), releases={REGISTRY_KEY: [CANDIDATE]},
                time=dict(now=NOW, published={REGISTRY_KEY: published}))


def held_original(binary, files):
    # Verify ordinary extraction succeeds so an input or process failure
    # cannot pass as the unsupported range-age control.
    baseline = request(files, HISTORY[0])
    baseline["config"] = json.dumps({"packageRules": [
        {"matchPackageNames": ["prettier"], "groupName": "aged"},
    ]})
    plan = call(binary, ["plan"], baseline)
    require(plan["dependencies"] > len(PINS) and not plan.get("workspaces"))
    require([(group["name"], group["checked_files"]) for group in plan["groups"]] ==
            [("aged", sorted(PINS))])
    baseline["config"] = json.dumps({"packageRules": RULES})
    result = subprocess.run(
        [binary, "plan"], input=json.dumps(baseline).encode(), env={},
        capture_output=True, timeout=15)
    require(result.returncode == 1 and not result.stdout and
            result.stderr == b"renovo: invalid or unsupported config\n")


def compare_projection(binary, files, reference):
    for published, row in zip(HISTORY, reference["groups"], strict=True):
        plan = call(binary, ["plan"], request(files, published))
        groups, warnings = normalize(plan, reference=False, require_checked_files=True)
        require(not warnings and plan["dependencies"] == len(PINS))
        affected = {}
        for path, label in sorted(row.items()):
            affected.setdefault(label, []).append(path)
        expected = {
            (label, tuple(("npm", "npm", "prettier", SPECS[path], path, "^" + CANDIDATE)
                          for path in paths)): 1 for label, paths in affected.items()
        }
        require(groups == expected)
        owner, = plan["workspaces"]
        require(owner["manager"] == "pnpm" and owner["root"] == "." and owner["manifest"] == ROOT
                and owner["members"] == [member + "/package.json" for member in MEMBERS]
                and owner["lockfile"] == LOCK)
        require(owner["shared_lock"] == dict(affected_groups=affected, conflicts=[],
                                             blockers=["shared_resolution_disabled"]))


def run(root, binary, snapshot):
    verify(root)
    files = read_snapshot(snapshot)
    projected = project(files)
    reference = capture(root, files)
    require(capture(root, projected) == reference)
    held_original(binary, files)
    compare_projection(binary, projected, reference)
    return dict(reference_importers=len(PINS), original_native_holds=1,
                projected_age_decisions=len(HISTORY) * len(PINS), revision=REVISION)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="prepared pinned Renovate checkout")
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--snapshot", type=Path, help="use already staged, digest-checked public files")
    args = parser.parse_args()
    try:
        with TemporaryDirectory() as directory:
            snapshot = args.snapshot
            if snapshot is None:
                snapshot = Path(directory) / "codex"
                stage(snapshot, inputs())
            print(json.dumps(run(args.root, args.binary.resolve(strict=True), snapshot)))
    except (KeyError, OSError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "public pnpm importer age comparison failed\n")
