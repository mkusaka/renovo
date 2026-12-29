#!/usr/bin/env python3
"""Regenerate three read-only branch identity captures from pinned Renovate."""
import argparse
from collections import defaultdict
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, normalize, require
from groups_oracle import verify

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures/oracle"
SLUGS = {"identity": None, "slug": "platform", "slug-manager": "{{manager}}"}
PROVIDERS = [
    ("npm", "npm", "npm/package.json"),
    ("bun", "npm", "bun/package.json"),
    ("dockerfile", "docker", "docker/Dockerfile"),
]
RELEASES = ["1.0.1", "1.4.0", "2.0.0", "3.0.0"]
PROBE = """
import { readFileSync } from 'node:fs';
import { getConfig } from './lib/config/defaults.ts';
import { generateBranchName } from './lib/workers/repository/updates/branch-name.ts';
const cases = JSON.parse(readFileSync(0, 'utf8'));
const branches = cases.map(({options, dep, next}) => {
  const [newMajor, newMinor] = next.split('.').map(Number);
  const updateType = newMajor > 1 ? 'major' : newMinor > 0 ? 'minor' : 'patch';
  const candidate = {
    ...getConfig(), ...options, depName: dep.name, packageName: dep.name,
    datasource: dep.datasource, manager: dep.manager, packageFile: dep.file,
    currentValue: dep.current, newValue: next, newVersion: next,
    updateType, newMajor, newMinor
  };
  generateBranchName(candidate);
  return candidate.branchName;
});
console.log(JSON.stringify({branches}));
"""


def snapshot(case):
    config = dict(groupName="Tooling", separateMultipleMajor=True,
                  separateMultipleMinor=True, separateMinorPatch=True, separateMajorMinor=True)
    if SLUGS[case]:
        config["groupSlug"] = SLUGS[case]
    data = dict(files={
        "npm/package.json": '{"dependencies":{"widget":"1.0.0"}}',
        "bun/package.json": '{"catalog":{"widget":"1.0.0"}}',
        "docker/Dockerfile": "FROM widget:1.0.0\n",
    }, config=json.dumps(config, separators=(",", ":")),
        releases={"npm:widget": RELEASES, "docker:widget": RELEASES})
    return (json.dumps(data, indent=2) + "\n").encode()


def display(case, branch):
    # Translate only the spelling of the observed branch, never its membership.
    variants = {"patch": " (patch)", "minor-1.4": " 1.4.x",
                "major-2": " (major) 2.x", "major-3": " (major) 3.x"}
    slugs = {"identity": ["tooling"], "slug": ["platform"],
             "slug-manager": [manager for manager, _, _ in PROVIDERS]}
    for slug in slugs[case]:
        for variant, suffix in variants.items():
            if branch == f"renovate/{variant}-{slug}":
                label = "Tooling" if case == "identity" else f"Tooling [{slug}]"
                return label + suffix
    raise ValueError("unrecognized upstream branch")


def capture(root):
    verify(root)
    rows = []
    for case in SLUGS:
        options = json.loads(load(snapshot(case))["config"])
        for manager, datasource, file in PROVIDERS:
            dep = dict(name="widget", current="1.0.0", file=file, manager=manager, datasource=datasource)
            rows.extend(dict(case=case, options=options, dep=dep, next=v) for v in RELEASES)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        input=json.dumps(rows).encode(), capture_output=True, timeout=300, check=True,
        cwd=root, env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true",
                       "LOG_LEVEL": "fatal"},
    )
    observed = load(proc.stdout)["branches"]
    require(isinstance(observed, list) and len(observed) == len(rows))
    results = {case: defaultdict(list) for case in SLUGS}
    for item, branch in zip(rows, observed, strict=True):
        require(isinstance(branch, str) and branch)
        results[item["case"]][branch].append(dict(dep=item["dep"], next=item["next"]))
    for case, partition in results.items():
        groups = [dict(name=display(case, branch), branch=branch, updates=updates)
                  for branch, updates in sorted(partition.items())]
        report = dict(schema=1, revision=REVISION, groups=groups, warnings=[],
                      snapshot_sha256=hashlib.sha256(snapshot(case)).hexdigest())
        normalize(report, reference=True)
        yield case, report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("output", type=Path, help="Existing scratch directory for captures")
    args = parser.parse_args()
    try:
        for case in SLUGS:
            require(snapshot(case) == (FIXTURES / f"{case}.snapshot.json").read_bytes())
        for case, report in capture(args.root.resolve()):
            with (args.output / f"{case}.capture.json").open("x", encoding="utf-8") as output:
                output.write(json.dumps(report, indent=2) + "\n")
    except (ValueError, TypeError, OSError, KeyError, subprocess.SubprocessError) as exc:
        print(f"Branch identity capture failed ({type(exc).__name__})", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
