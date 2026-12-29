#!/usr/bin/env python3
"""Compare Cargo caret ranges, release buckets and branch partitions on frozen self-host inputs."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from compare import REVISION, compare, load, normalize, require
from groups_oracle import verify

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures/cargo-ranges"
SNAPSHOT = FIXTURES / "self.snapshot.json"
REFERENCE = FIXTURES / "self.reference.json"
PROBE = """
import { readFileSync } from 'node:fs';
import { GlobalConfig } from './lib/config/global.ts';
import { getConfig } from './lib/config/defaults.ts';
import { mergeChildConfig } from './lib/config/utils.ts';
import { extractPackageFile } from './lib/modules/manager/cargo/extract.ts';
import { getRangeStrategy } from './lib/modules/manager/cargo/range.ts';
import cargo from './lib/modules/versioning/cargo/index.ts';
import { groupReleasesIntoBuckets } from './lib/workers/repository/process/lookup/bucket.ts';
import { generateUpdate } from './lib/workers/repository/process/lookup/generate.ts';
import { branchifyUpgrades } from './lib/workers/repository/updates/branchify.ts';
import { normalizeDepNames } from './lib/workers/repository/extract/manager-files.ts';
GlobalConfig.set({localDir:process.env.HOME});
const snapshot = JSON.parse(readFileSync(0,'utf8'));
const config = mergeChildConfig(
  {...getConfig(), errors:[], warnings:[], semanticCommits:'disabled'},
  JSON.parse(snapshot.config));
const files = [], observed = [];
for (const packageFile of ['Cargo.toml','fuzz/Cargo.toml']) {
  const extracted = await extractPackageFile(snapshot.files[packageFile],packageFile);
  for (const dep of extracted.deps) {
    dep.updates=[];
    if (!dep.currentValue) continue;
    normalizeDepNames(dep);
    const {depName, currentValue} = dep;
    const versions = snapshot.releases['crate:'+depName];
    const [locked, ...candidates] = versions;
    const rangeStrategy = getRangeStrategy({currentValue,rangeStrategy:'auto'});
    if (!cargo.matches(locked,currentValue) || dep.datasource!=='crate') throw Error('Expected locked registry version');
    observed.push({packageFile,depName,currentValue,locked,
      unchanged:cargo.getNewValue({currentValue,currentVersion:locked,newVersion:locked,rangeStrategy})});
    const buckets = groupReleasesIntoBuckets(config,locked,candidates.map(version=>({version})),cargo);
    for (const [bucket,items] of Object.entries(buckets)) {
      const release = items.at(-1);
      const update = await generateUpdate({...config,...dep},currentValue,cargo,rangeStrategy,locked,bucket,release,new Set(versions));
      if (update.newValue!==currentValue) dep.updates.push(update);
    }
  }
  files.push({...extracted,packageFile});
}
const report = await branchifyUpgrades(config,{cargo:files});
if(report.warnings.length||report.errors.length) throw Error('Unexpected diagnostic');
const groups = report.branches.map(b=>({
  branch:b.branchName,title:b.groupName,
  updates:b.upgrades.map(u=>({dep:{manager:u.manager,datasource:u.datasource,name:u.depName,
    current:u.currentValue,file:u.packageFile},next:u.newValue}))
}));
console.log(JSON.stringify({groups,observed,warnings:report.warnings}));
"""


def capture(root, data):
    verify(root)
    fixture = load(data)
    require(load(fixture["config"]) == {
        "groupName": "self", "separateMajorMinor": True, "separateMultipleMajor": True,
    })
    with TemporaryDirectory() as scratch:
        proc = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={scratch}",
             "--input-type=module", "-e", PROBE],
            input=data, cwd=root, capture_output=True, check=True, timeout=300,
            env={"PATH": os.environ["PATH"], "HOME": scratch,
                 "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
        )
        return load(proc.stdout)


def translate(data, result):
    """Only translate known branch spellings, leaving all observed memberships intact."""
    labels = {"renovate/self": "self", **{
        f"renovate/major-{major}-self": f"self (major) {major}.x" for major in (1, 2, 3)
    }}
    for group in result["groups"]:
        require(group["title"] == "self")
        group["name"] = labels[group["branch"]]
    result.update(schema=1, revision=REVISION, snapshot_sha256=hashlib.sha256(data).hexdigest())
    validate(data, result)
    return result


def validate(data, report):
    require(report["revision"] == REVISION)
    require(report["snapshot_sha256"] == hashlib.sha256(data).hexdigest())
    groups, warnings = normalize(report, reference=True)
    require(not warnings and groups.total() == 4)
    releases = load(data)["releases"]
    require(len(report["observed"]) == len(releases))
    require({f"crate:{item['depName']}" for item in report["observed"]} == set(releases))
    for item in report["observed"]:
        require(item["unchanged"] == item["currentValue"])
        require(item["locked"] == releases[f"crate:{item['depName']}"][0])


def check(binary, data, report):
    validate(data, report)
    expected = sorted((row["packageFile"], row["depName"], row["currentValue"])
                      for row in report["observed"])
    output = subprocess.run([binary, "extract"], input=data, capture_output=True,
                            timeout=60, check=True, env={})
    rows = json.loads(output.stdout)
    require(all(row["datasource"] == "crate" and row["manager"] == "cargo" for row in rows))
    require(sorted((row["file"], row["name"], row["current"]) for row in rows) == expected)
    locked = load(data)
    locked["releases"] = {name: values[:1] for name, values in locked["releases"].items()}
    run = subprocess.run([binary, "plan"], input=json.dumps(locked).encode(), env={},
                         timeout=60, check=True, capture_output=True)
    plan = load(run.stdout)
    require(not plan["warnings"] and not plan["groups"] and plan["dependencies"] == len(rows))
    print(f"Cargo requirements: {len(rows)} matched, locked-only changes: 0")
    return compare(data, report, binary)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--capture", type=Path, help="Regenerate from a verified Renovate checkout")
    parser.add_argument("--binary", default="target/debug/renovo")
    parser.add_argument("--reference", type=Path, default=REFERENCE)
    args = parser.parse_args()
    try:
        data = SNAPSHOT.read_bytes()
        if args.capture:
            report = translate(data, capture(args.capture.resolve(), data))
            print(json.dumps(report, indent=2))
            return 0
        return check(args.binary, data, load(args.reference.read_bytes()))
    except (KeyError, OSError, ValueError, TypeError, IndexError, subprocess.SubprocessError):
        print("Invalid Cargo capture or comparison failed.", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
