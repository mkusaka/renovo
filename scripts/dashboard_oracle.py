#!/usr/bin/env python3
"""Compare trusted lifecycle presets with Renovate's offline dashboard and branch decisions."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, require
from groups_oracle import verify

DISPLAY = ":dependencyDashboard"
DISABLE = ":disableDependencyDashboard"
APPROVAL = ":dependencyDashboardApproval"
MAJOR = ":approveMajorUpdates"
PROFILES = [
    {},
    {"extends": [DISPLAY]},
    {"extends": [DISPLAY, DISABLE]},
    {"extends": [DISABLE, DISPLAY]},
    {"extends": [DISPLAY], "dependencyDashboard": {"enabled": False}},
    {"extends": [DISABLE], "dependencyDashboard": {"enabled": True}},
    {"extends": [APPROVAL]},
    {"extends": [APPROVAL], "dependencyDashboardApproval": False},
    {"extends": [MAJOR]},
    {"extends": [MAJOR, DISPLAY], "dependencyDashboardApproval": False},
    {"extends": [MAJOR, APPROVAL]},
    *({"extends": [DISPLAY, f":prHourlyLimit{limit}"]} for limit in (1, 2, 4, "None")),
    *({"extends": [DISPLAY, f":prConcurrentLimit{limit}"]} for limit in (10, 20, "None")),
    {"extends": [DISPLAY, ":prHourlyLimit4", ":prHourlyLimit1"], "prHourlyLimit": 2},
    {"extends": [DISPLAY, ":prConcurrentLimit10"], "prConcurrentLimit": 1},
]
PROBE = """
import {readFileSync} from 'node:fs';
import {getConfig} from './lib/config/defaults.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';
import {readDashboardBody} from './lib/workers/repository/dependency-dashboard.ts';
import {calcLimit} from './lib/workers/global/limits.ts';
import platforms from './lib/modules/platform/api.ts';
import {setPlatformApi} from './lib/modules/platform/index.ts';
let dashboard=false;
platforms.set('local',{findIssue:async()=>{dashboard=true; return null;}});
setPlatformApi('local');
const results=[];
for (const profile of JSON.parse(readFileSync(0,'utf8'))) {
  const resolved=await resolveConfigPresets(profile);
  // Renovo's existing trusted supervisor defaults to unlimited when no limit is supplied.
  const config=mergeChildConfig({...getConfig(),errors:[],warnings:[],semanticCommits:'disabled',
    prConcurrentLimit:0,prHourlyLimit:0,groupName:'sample',separateMajorMinor:false},resolved.config);
  dashboard=false;
  await readDashboardBody(config);
  for (const versions of [['1.1.0'],['2.0.0'],['1.1.0','2.0.0']]) {
    const deps=versions.map((v,i)=>({depName:'widget-'+i,packageName:'widget-'+i,datasource:'npm',
      currentValue:'1.0.0',updates:[{newValue:v,newVersion:v,newMajor:Number(v[0]),newMinor:Number(v[2]),
        updateType:v[0]==='2'?'major':'minor'}]}));
    const report=await branchifyUpgrades(config,{npm:[{packageFile:'package.json',deps}]});
    if(report.branches.length!==1||report.errors.length||report.warnings.length)throw Error();
    const [branch]=report.branches;
    results.push({versions,dashboard,approval:branch.dependencyDashboardApproval,
      hourly:calcLimit(branch.upgrades,'prHourlyLimit'),concurrent:calcLimit(branch.upgrades,'prConcurrentLimit')});
  }
}
console.log(JSON.stringify({results}));
"""


def group(name, versions):
    return {"name": name, "updates": [
        {"dep": {"file": "package.json", "name": f"widget-{i}", "manager": "npm",
                 "datasource": "npm", "current": "1.0.0"}, "next": version}
        for i, version in enumerate(versions)]}


def compare(root, binary):
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(PROFILES).encode(), capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    rows = load(proc.stdout)["results"]
    require(len(rows) == len(PROFILES)*3)
    checks = 0
    for i, row in enumerate(rows):
        hourly, concurrent = row["hourly"], row["concurrent"]
        require(hourly in (0, 1, 2, 4) and concurrent in (0, 1, 10, 20))
        for at_limit in (False, True):
            used = (hourly or 20) if at_limit else (hourly or 20)-1
            count = (concurrent or 20) if at_limit else (concurrent or 20)-1
            desired = group("sample", row["versions"])
            # Unmatched owned PRs still occupy concurrency until actually closed.
            opened = [{"number": j+1, "group": group(f"other-{j}", ["1.1.0"]),
                       "bot_owned": True, "manually_edited": False, "head": "b"*40} for j in range(count)]
            state = dict(base="a"*40, complete=True, policy=PROFILES[i//3], created_last_hour=used,
                         desired=[desired], open=opened)
            proc = subprocess.run([binary, "lifecycle"], input=json.dumps(state).encode(),
                                  capture_output=True, env={}, check=True, timeout=15)
            result = load(proc.stdout)
            require(not proc.stderr and (result["dashboard_update"] is not None) == row["dashboard"])
            sample, = [d for d in result["decisions"] if d["group"] == "sample"]
            action = ("request_approval" if row["approval"] else "hold_quota"
                      if at_limit and (hourly or concurrent) else "create")
            require(sample["action"] == action)
            if row["dashboard"]:
                entry, = result["dashboard_update"]
                require(entry["approval_required"] == row["approval"])
                require(entry["waiting_for_quota"] == (action == "hold_quota"))
            checks += 1
    return dict(revision=REVISION, profiles=len(PROFILES), upstream_branches=len(rows),
                lifecycle_checks=checks, different=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/debug/renovo")
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary), sort_keys=True))
    except (ValueError, OSError, TypeError, KeyError, subprocess.SubprocessError):
        sys.exit("Dashboard comparison failed or unavailable")
