#!/usr/bin/env python3
"""Compare pinned Bun manager extraction, grouping and edits on exact leaves.

Renovate delegates artifact regeneration to Bun. Compare the Renovo lock bytes
against independently verified receipts, without invoking a package manager.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory

from compare import REVISION, load, require, updates
from groups_oracle import verify
from yarn_oracle import CASES, NAMES, RECEIPTS, receipts, run_case

CAPTURE = Path(__file__).with_name("bun_reference.json")
PROBE = """
import { readFileSync } from 'node:fs';
import { GlobalConfig } from './lib/config/global.ts';
import { getConfig } from './lib/config/defaults.ts';
import { mergeChildConfig } from './lib/config/utils.ts';
import { extractAllPackageFiles } from './lib/modules/manager/bun/extract.ts';
import { updateDependency } from './lib/modules/manager/bun/update.ts';
import { branchifyUpgrades } from './lib/workers/repository/updates/branchify.ts';
import { normalizeDepNames } from './lib/workers/repository/extract/manager-files.ts';
import { getDatasourceFor } from './lib/modules/datasource/common.ts';
import { lookupUpdates } from './lib/workers/repository/process/lookup/index.ts';
import { applyPackageRules } from './lib/util/package-rules/index.ts';
import {mock} from 'node:test';
GlobalConfig.set({localDir:process.env.HOME});
const cases = JSON.parse(readFileSync(0, 'utf8'));
const packageFile = 'package.json';
const results = [];
const noLock = await extractAllPackageFiles({}, [packageFile]);
for (const selected of cases) {
  const all = await extractAllPackageFiles({}, [packageFile,'bun.lock']);
  if (all.length !== 1 || all[0].deps.length !== 2) throw Error('unexpected input');
  const extracted = all[0];
  let fileContent = readFileSync(process.env.HOME + '/' + packageFile,'utf8');
  const types = {};
  for (const [depIndex,dep] of extracted.deps.entries()) {
    normalizeDepNames(dep);
    types[dep.depName] = dep.depType;
    dep.updates = [];
    if (!selected.includes(dep.depName)) continue;
    const update = {newVersion:'1.1.0',newValue:'1.1.0',newMajor:1,newMinor:1,updateType:'minor'};
    const upgrade = {...dep,...update,depIndex,packageFile,manager:'bun'};
    fileContent = updateDependency({fileContent,packageFile,upgrade});
    dep.updates = [update];
  }
  const options = mergeChildConfig({...getConfig(),errors:[],warnings:[],semanticCommits:'disabled'},
    {groupName:'weekly'});
  const displayNames = [];
  for (const groupSingleUpdates of [false,true]) {
    const view = await branchifyUpgrades({...options,groupSingleUpdates},structuredClone({bun:[extracted]}));
    if (view.errors.length || view.warnings.length || view.branches.length !== 1)
      throw Error('unexpected presentation branches');
    displayNames.push(view.branches[0].groupName ?? null);
  }
  const report = await branchifyUpgrades(options,{bun:[extracted]});
  if (report.errors.length || report.warnings.length || report.branches.length !== 1)
    throw Error('unexpected branches');
  const branch = report.branches[0];
  const group = {name:branch.groupName,updates:branch.upgrades.map(u => ({
    dep:{manager:u.manager,datasource:u.datasource,name:u.depName,current:u.currentValue,file:u.packageFile},
    next:u.newValue
  }))};
  results.push({displayNames,group,manifest:fileContent,lockFiles:extracted.lockFiles,types});
}
mock.timers.enable({apis:['Date'],now:1700000000000});
const registry=getDatasourceFor('npm');
const [current]=await extractAllPackageFiles({},[packageFile,'bun.lock']);
const labels={};
for (const dep of current.deps) {
  normalizeDepNames(dep);
  if(dep.currentValue!=='1.0.0' || dep.datasource!=='npm' || dep.skipReason) throw Error();
  const seconds=dep.depName==='demo'?86400:86399;
  const stamp=new Date(Date.now()-seconds*1000).toISOString();
  let queried=false;
  registry.getReleases=async()=>{
    queried=true;
    return {releases:[{version:'1.0.0',releaseTimestamp:stamp},
                      {version:'1.1.0',releaseTimestamp:new Date(Date.now()-1000).toISOString()}]};
  };
  const options=await applyPackageRules({...getConfig(),...dep,manager:'bun',packageFile,groupName:'recent',
    packageRules:[{matchCurrentAge:'>= 1 day',groupName:'old'}]});
  const {val,err}=(await lookupUpdates(options)).unwrap();
  if (!queried || err || val.currentVersion!=='1.0.0' || val.currentVersionTimestamp!==stamp ||
      val.updates.length!==1 || val.updates[0].newValue!=='1.1.0') throw Error();
  labels[dep.depName]=(await applyPackageRules({...options,currentVersionTimestamp:val.currentVersionTimestamp})).groupName;
}
console.log(JSON.stringify({withoutLock:noLock.length,results,labels}));
"""


def evidence():
    pairs = receipts()
    for pair in pairs:
        for side in ("old", "new"):
            row = pair[side]
            row["resolved"] = row["resolved"].split("#")[0].replace("registry.yarnpkg.com", "registry.npmjs.org")
    return pairs


def fixture(pairs, selected):
    a, b = [pair["new" if i in selected else "old"] for i, pair in enumerate(pairs)]
    manifest = {"name": "fixture", "private": True, "dependencies": {"demo": a["version"]},
                "devDependencies": {"@org/two": b["version"]}}
    lock = """{
  "lockfileVersion": 2,
  "configVersion": 1,
  "workspaces": {
    "": {
      "name": "fixture",
      "dependencies": {
        "demo": "%s",
      },
      "devDependencies": {
        "@org/two": "%s",
      },
    },
  },
  "packages": {
    "@org/two": ["@org/two@%s", "", {}, "%s"],

    "demo": ["demo@%s", "", {}, "%s"],
  },
}
""" % (a["version"], b["version"], b["version"], b["integrity"], a["version"], a["integrity"])
    return {"package.json": json.dumps(manifest, indent=2) + "\n", "bun.lock": lock}


def capture(root, original):
    verify(root)
    with TemporaryDirectory() as home:
        for name, content in original.items():
            Path(home, name).write_bytes(content.encode())
        data = [[NAMES[i] for i in items] for items in CASES]
        proc = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", "--allow-fs-read=" + home,
             "--input-type=module", "-e", PROBE],
            input=json.dumps(data).encode(), cwd=root, timeout=180, capture_output=True, check=True,
            env={"PATH": os.environ["PATH"], "HOME": home, "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
        )
        ref = load(proc.stdout)
    ref.update(revision=REVISION, evidence_sha256=hashlib.sha256(RECEIPTS.read_bytes()).hexdigest())
    return ref


def compare(ref, runs):
    require(ref["revision"] == REVISION and ref["withoutLock"] == 0)
    require(ref["evidence_sha256"] == hashlib.sha256(RECEIPTS.read_bytes()).hexdigest())
    pairs = evidence()
    for selected, row, (group, actual) in zip(CASES, ref["results"], runs, strict=True):
        require(actual == fixture(pairs, selected))
        require(row["lockFiles"] == ["bun.lock"])
        require(row["types"] == {"demo": "dependencies", "@org/two": "devDependencies"})
        require(row["manifest"] == actual["package.json"])
        require(row["group"].get("name") == ("weekly" if len(selected) > 1 else None))
        require(group["name"] == "weekly")
        require(row["displayNames"] == [row["group"].get("name"), "weekly"])
        require(group["display_names"] == row["displayNames"])
        for report in (row["group"], group):
            require(sorted(updates(report["updates"])) == sorted(
                ("bun", "npm", NAMES[i], "1.0.0", "package.json", "1.1.0") for i in selected))
    return dict(branches=3, manifest_matches=3, receipt_lock_matches=3,
                manager_identity_matches=4, display_name_matches=6)


def current_labels(binary, files):
    now = 1700000000
    inputs = dict(files=files, releases={"npm:" + name: ["1.1.0"] for name in NAMES},
                  config="{groupName:'recent',packageRules:[{matchCurrentAge:'>= 1 day',groupName:'old'}]}",
                  time=dict(now=now, published={"npm:demo": {"1.0.0": now - 86400},
                                                "npm:@org/two": {"1.0.0": now - 86399}}))
    proc = subprocess.run([binary, "plan"], input=json.dumps(inputs).encode(),
                          timeout=30, check=True, capture_output=True, env={})
    result = load(proc.stdout)
    require(not proc.stderr and not result["warnings"] and result["dependencies"] == len(NAMES))
    labels = {}
    for group in result["groups"]:
        job, = group["jobs"]
        update, = job["updates"]
        require(job["manager"] == "bun" and update["next"] == "1.1.0")
        labels[update["dep"]["name"]] = group["name"]
    require(len(result["groups"]) == len(labels) == len(NAMES))
    return labels


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--root", type=Path, help="Recheck the captured results using pinned Renovate")
    args = parser.parse_args()
    try:
        pairs = evidence()
        binary = args.binary.resolve(strict=True)
        runs = [run_case(binary, pairs, selected, manager="bun", render=fixture) for selected in CASES]
        ref = load(CAPTURE.read_bytes())
        report = compare(ref, runs)
        if args.root:
            original = fixture(pairs, ())
            observed = capture(args.root.resolve(strict=True), original)
            require(observed.pop("labels") == current_labels(binary, original) ==
                    {"demo": "old", "@org/two": "recent"})
            require(observed == ref)
        print(json.dumps(dict(report, pinned_source_checked=bool(args.root))))
    except (OSError, ValueError, TypeError, KeyError, tarfile.TarError, subprocess.SubprocessError):
        sys.exit("Bun reference comparison failed")


if __name__ == "__main__":
    main()
