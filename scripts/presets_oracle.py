#!/usr/bin/env python3
"""Measure the explicit group:recommended selectors and mixed-manager branches."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, compare, load, normalize, require
from groups_oracle import verify

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures/presets"
SNAPSHOT = FIXTURES / "recommended.snapshot.json"
REFERENCE = FIXTURES / "recommended.reference.json"
SNAPSHOT_HASH = "5bd6c02083b766d632e1365f7af3029d2fcbaddd49cc8a0110126b949ae5ef9b"
RULES_HASH = "c643433635fe51c8c0c00c0e10fc5dfadfc5433d02f54f9c1e7de8cf8848a7fe"
PROBE = """
import { readFileSync } from 'node:fs';
import { getConfig } from './lib/config/defaults.ts';
import { mergeChildConfig } from './lib/config/utils.ts';
import { resolveConfigPresets } from './lib/config/presets/index.ts';
import { applyPackageRules } from './lib/util/package-rules/index.ts';
import { branchifyUpgrades } from './lib/workers/repository/updates/branchify.ts';
const snapshot = JSON.parse(readFileSync(0, 'utf8'));
const resolved = (await resolveConfigPresets({extends:['group:recommended']})).config;
const config = mergeChildConfig({...getConfig(),errors:[],warnings:[],semanticCommits:'disabled'},resolved);
const cases = {
  npm:['npm','package.json'],
  packagist:['composer','composer.json'],
  'github-tags':['github-actions','.github/workflows/ci.yml'],
  docker:['dockerfile','Dockerfile']
};
const files = {}, selectors = [];
for (const [key, [next]] of Object.entries(snapshot.releases)) {
  const [datasource,name] = key.split(':');
  const [manager,packageFile] = cases[datasource];
  const dep = {depName:name, packageName:name, datasource,currentValue:'1.0.0'};
  if(snapshot.sources[key]) dep.sourceUrl = snapshot.sources[key];
  const [newMajor,newMinor] = next.split('.').map(Number);
  const updateType = newMajor===2 ? 'major' : 'minor';
  const update = {newMajor,newMinor,newValue:next,newVersion:next,updateType};
  const policy = await applyPackageRules({...config,...dep,...update,manager,packageFile});
  selectors.push({key,title:policy.groupName??null,slug:policy.groupSlug??null});
  files[manager] ??= [{packageFile,deps:[]}];
  files[manager][0].deps.push({...dep,updates:[update]});
}
const report=await branchifyUpgrades(config,files);
if (report.warnings.length || report.errors.length) throw Error('Unexpected diagnostics');
const branches=report.branches.map(b=>({
  branch:b.branchName,
  updates:b.upgrades.map(u=>({dep:{manager:u.manager,datasource:u.datasource,name:u.depName,
    current:u.currentValue,file:u.packageFile},next:u.newValue}))
}));
console.log(JSON.stringify({rules:resolved.packageRules,selectors,branches}));
"""


def projection(rules):
    require(len(rules) == 57)
    topics = [r["commitMessageTopic"] for r in rules if "groupName" not in r]
    require(topics == ["Node.js", "Gradle"])
    explicit = [{k: v for k, v in rule.items() if k != "description"}
                for rule in rules if "groupName" in rule]
    canonical = json.dumps(explicit, sort_keys=True, separators=(",", ":")).encode()
    digest = hashlib.sha256(canonical).hexdigest()
    require(digest == RULES_HASH)
    return digest


def capture(root, snapshot):
    require(hashlib.sha256(snapshot).hexdigest() == SNAPSHOT_HASH)
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=snapshot, capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    observed = load(proc.stdout)
    return dict(schema=1, revision=REVISION, snapshot_sha256=SNAPSHOT_HASH,
                projection_sha256=projection(observed["rules"]), selectors=observed["selectors"],
                groups=observed["branches"], warnings=[])


def validate(snapshot, report, *, generating=False):
    require(hashlib.sha256(snapshot).hexdigest() == report["snapshot_sha256"] == SNAPSHOT_HASH)
    require(report["revision"] == REVISION and report["projection_sha256"] == RULES_HASH)
    releases = load(snapshot)["releases"]
    selectors = {item["key"]: item for item in report["selectors"]}
    require(len(selectors) == len(report["selectors"]) and selectors.keys() == releases.keys())
    branches = set()
    seen = set()
    for group in report["groups"]:
        branch = group["branch"]
        require(branch.startswith("renovate/") and branch not in branches)
        branches.add(branch)
        labels = set()
        for update in group["updates"]:
            dep = update["dep"]
            key = dep["datasource"] + ":" + dep["name"]
            require(key not in seen and dep["current"] == "1.0.0")
            require(releases[key] == [update["next"]])
            seen.add(key)
            match = selectors[key]
            label = match["title"] or key
            if match["slug"]:
                label += f' [{match["slug"]}]'
            if update["next"] == "2.0.0":
                label += " (major)"
            labels.add(label)
        require(len(labels) == 1)
        if generating:
            group["name"] = next(iter(labels))
        require(labels == {group["name"]})
    require(seen == releases.keys() and len(branches) == 8)
    groups, warnings = normalize(report, reference=True)
    require(not warnings and groups.total() == len(branches))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--capture", type=Path)
    mode.add_argument("--reference", type=Path, default=REFERENCE)
    parser.add_argument("--binary", default="target/debug/renovo")
    args = parser.parse_args()
    try:
        snapshot = SNAPSHOT.read_bytes()
        if args.capture:
            report = capture(args.capture.resolve(), snapshot)
            validate(snapshot, report, generating=True)
            print(json.dumps(report, indent=2, sort_keys=True))
            return 0
        report = load(args.reference.read_bytes())
        validate(snapshot, report)
        return compare(snapshot, report, args.binary)
    except (OSError, ValueError, KeyError, AttributeError, TypeError, subprocess.SubprocessError):
        print("Invalid preset reference or comparison failed.", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
