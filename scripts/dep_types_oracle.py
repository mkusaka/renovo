#!/usr/bin/env python3
"""Replay npm section and alias grouping under two orders of the same rules."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, compare, load, normalize, require
from groups_oracle import verify

ROOT = Path(__file__).resolve().parents[1] / "fixtures/dep-types"
SNAPSHOT = ROOT / "npm.snapshot.json"
REFERENCE = ROOT / "npm.reference.json"
DIGEST = "bccce40af440cfc776509718a84b0481051740fecc99ef649fd7ce7845ca9000"
PROBE = """
import { readFileSync } from 'node:fs';
import { getConfig } from './lib/config/defaults.ts';
import { mergeChildConfig } from './lib/config/utils.ts';
import { extractPackageJson } from './lib/modules/manager/npm/extract/common/package-file.ts';
import { normalizeDepNames } from './lib/workers/repository/extract/manager-files.ts';
import { applyPackageRules } from './lib/util/package-rules/index.ts';
import { branchifyUpgrades } from './lib/workers/repository/updates/branchify.ts';
const snapshot = JSON.parse(readFileSync(0,'utf8'));
async function observe(options) {
const config = mergeChildConfig({...getConfig(),errors:[],warnings:[],semanticCommits:'disabled'},
                                 options);
const files=[], types=[];
for (const [file, text] of Object.entries(snapshot.files)) {
  const extracted=extractPackageJson(JSON.parse(text),file);
  const deps=[];
  for (const dep of extracted.deps) {
    normalizeDepNames(dep);
    const policy = await applyPackageRules({...config, ...dep, manager:'npm', packageFile:file});
    const enabled=policy.enabled!==false;
    const {depType, packageName, depName, currentValue} = dep;
    types.push({file,depType,packageName,depName,currentValue,enabled,group:policy.groupName??null});
    if(!enabled) continue;
    const [next]=snapshot.releases['npm:'+packageName];
    if(next!=='1.1.0'||currentValue!=='1.0.0') throw Error('Unexpected release');
    dep.updates=[{newValue:next,newVersion:next,newMajor:1,updateType:'minor'}];
    deps.push(dep);
  }
  files.push({...extracted,packageFile:file,deps});
}
const result=await branchifyUpgrades(config,{npm:files});
if (result.errors.length || result.warnings.length) throw Error('Unexpected diagnostic');
const groups=result.branches.map(b=>({name:b.groupName,updates:b.upgrades.map(u=>({
  dep:{manager:u.manager,datasource:u.datasource,name:u.packageName,current:u.currentValue,file:u.packageFile},next:u.newValue
}))}));
return {types,groups,warnings:result.warnings};
}
const primary=await observe(JSON.parse(snapshot.config));
const reversed=JSON.parse(snapshot.config);
[reversed.packageRules[0],reversed.packageRules[1]]=[reversed.packageRules[1],reversed.packageRules[0]];
console.log(JSON.stringify({primary,reversed:await observe(reversed)}));
"""


def variants(data):
    require(hashlib.sha256(data).hexdigest() == DIGEST)
    snapshot = load(data)
    config = load(snapshot["config"])
    rules = config["packageRules"]
    rules[0], rules[1] = rules[1], rules[0]
    snapshot["config"] = json.dumps(config, separators=(",", ":"))
    return {"primary": data, "reversed": json.dumps(snapshot, indent=2).encode()}


def capture(root, data):
    inputs = variants(data)
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=data, capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    report = load(proc.stdout)
    for key, snapshot in inputs.items():
        report[key].update(schema=1, revision=REVISION, snapshot_sha256=hashlib.sha256(snapshot).hexdigest())
    return report


def validate(data, report):
    inputs = variants(data)
    require(report.keys() == inputs.keys())
    for key, snapshot in inputs.items():
        case = report[key]
        require(case["revision"] == REVISION and case["snapshot_sha256"] == hashlib.sha256(snapshot).hexdigest())
        groups, warnings = normalize(case, reference=True)
        require(not warnings and groups.total() == (3 if key == "primary" else 2))
        expected = []
        for path, body in load(snapshot)["files"].items():
            for section, entries in load(body).items():
                if section == "packageManager":
                    name, version = entries.split("@")
                    entries = {name: version}
                for alias, version in entries.items():
                    package = alias
                    if version.startswith("npm:"):
                        package, version = version[4:].rsplit("@", 1)
                    label = "runtime"
                    if section == "packageManager":
                        label = "tools"
                    elif section == "peerDependencies":
                        label = None
                    elif section == "devDependencies" and key == "primary":
                        label = "development"
                    expected.append(dict(file=path, depName=alias, packageName=package, depType=section,
                                         currentValue=version, enabled=label is not None, group=label))
        require(case["types"] == expected)
        rows = sorted((name, *row) for (name, updates), n in groups.items() for _ in range(n) for row in updates)
        require(rows == sorted((dep["group"], "npm", "npm", dep["packageName"], dep["currentValue"],
                                dep["file"], "1.1.0") for dep in expected if dep["enabled"]))
    return inputs


def replay(data, report, binary):
    inputs = validate(data, report)
    # Include disabled peers in extraction checks. Group comparison alone
    # cannot distinguish a disabled dependency from a missing extraction.
    extraction = subprocess.run([binary, "extract"], input=data, env={}, capture_output=True,
                                check=True, timeout=60)
    expected = sorted((dep["file"], dep["packageName"], dep["currentValue"])
                      for dep in report["primary"]["types"])
    actual = json.loads(extraction.stdout)
    require(all(dep["manager"] == dep["datasource"] == "npm" for dep in actual))
    require(sorted((dep["file"], dep["name"], dep["current"]) for dep in actual) == expected)
    print(f"npm declarations: {len(expected)} matched, rule orders: {len(inputs)}")
    return max(compare(snapshot, report[key], binary) for key, snapshot in inputs.items())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--capture", type=Path, help="Prepared pinned Renovate root")
    source.add_argument("--reference", type=Path, default=REFERENCE)
    parser.add_argument("--binary", default="target/debug/renovo")
    args = parser.parse_args()
    try:
        data = SNAPSHOT.read_bytes()
        if args.capture:
            report = capture(args.capture.resolve(), data)
            validate(data, report)
            print(json.dumps(report, indent=2))
            return 0
        return replay(data, load(args.reference.read_bytes()), args.binary)
    except (OSError, ValueError, KeyError, TypeError, AttributeError, subprocess.SubprocessError):
        print("Invalid dependency type capture or comparison failed.", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
