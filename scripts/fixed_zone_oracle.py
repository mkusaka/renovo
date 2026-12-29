#!/usr/bin/env python3
"""Check fixed whole-hour timezone aliases against pinned Renovate decisions."""
import argparse
from datetime import datetime
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, normalize, require
from groups_oracle import verify

ZONES = (
    "UTC", "Etc/UTC", "Etc/GMT", "Etc/GMT0", "Etc/GMT+0", "Etc/GMT-0",
    *(f"Etc/GMT+{n}" for n in range(1, 13)),
    *(f"Etc/GMT-{n}" for n in range(1, 15)),
)
INSTANTS = (
    "2024-01-01T00:00:00Z", "2024-02-29T14:59:59Z", "2024-02-29T15:00:00Z",
    "2024-03-01T00:00:00Z", "2024-07-01T00:00:00Z", "2024-12-31T23:59:59Z",
)
WINDOWS = (
    *(f"* {hour} * * *" for hour in range(24)),
    "* * L FEB *", "* * 1 MAR FRI", "* * * * MON#1", "* * 31 DEC *",
    "monthly", "after 10pm and before 5am every weekday",
)
PROBE = r"""
import {readFileSync} from 'node:fs';
import {Settings} from 'luxon';
import {migrateConfig} from './lib/config/migration.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {hasValidTimezone,hasValidSchedule,isScheduledNow} from './lib/workers/repository/update/branch/schedule.ts';
const {zones,instants,windows}=JSON.parse(readFileSync(0,'utf8'));
const schedules=windows.map(text=>{
  const {schedule}=migrateConfig({schedule:[text]}).migratedConfig;
  if(!schedule?.length || !hasValidSchedule(schedule)[0]) throw Error('Invalid window');
  return schedule;
});
const result={};
for(const name of zones) {
  const {config:{timezone}}=await resolveConfigPresets({extends:[':timezone('+name+')']});
  if(timezone!==name||!hasValidTimezone(timezone)[0]) throw Error('Invalid zone');
  result[name]=instants.map(when=>{
    Settings.now=()=>Date.parse(when);
    return schedules.map(schedule=>isScheduledNow({timezone,schedule})?'1':'0').join('');
  });
}
console.log(JSON.stringify(result));
"""


def compare(root, binary):
    verify(root)
    payload = json.dumps(dict(zones=ZONES, instants=INSTANTS, windows=WINDOWS))
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=payload.encode(), capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "TZ": "UTC", "LOG_LEVEL": "fatal",
             "RENOVATE_X_IGNORE_RE2": "true"},
    )
    observed = load(proc.stdout)
    require(set(observed) == set(ZONES))
    names = [f"window-{i}" for i in range(len(WINDOWS))]
    rules = [{"matchPackageNames": [name], "schedule": [text]}
             for name, text in zip(names, WINDOWS, strict=True)]
    snapshot = {
        "files": {"package.json": json.dumps({"dependencies": dict.fromkeys(names, "1.0.0")})},
        "releases": {"npm:" + name: ["1.1.0"] for name in names},
    }
    for zone in ZONES:
        for index, (when, bits) in enumerate(zip(INSTANTS, observed[zone], strict=True)):
            require(len(bits) == len(WINDOWS) and set(bits) <= {"0", "1"})
            require(bits[:24].count("1") == 1)
            settings = {"timezone": zone} if index % 2 else {"extends": [f":timezone({zone})"]}
            snapshot["config"] = json.dumps(dict(settings, packageRules=rules, groupName="batch"))
            snapshot["time"] = {"now": int(datetime.fromisoformat(when).timestamp())}
            proc = subprocess.run([binary, "plan"], input=json.dumps(snapshot).encode(),
                                  env={}, capture_output=True, check=True, timeout=30)
            report = load(proc.stdout)
            require(not proc.stderr and report["dependencies"] == len(names))
            groups, warnings = normalize(report, reference=False)
            rows = sorted(("npm", "npm", name, "1.0.0", "package.json", "1.1.0")
                          for name, bit in zip(names, bits, strict=True) if bit == "1")
            require(not warnings and groups == {("batch", tuple(rows)): 1})
    return {"revision": REVISION, "zones": len(ZONES), "instants": len(INSTANTS),
            "decisions": len(ZONES) * len(INSTANTS) * len(WINDOWS), "different": 0}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/debug/renovo")
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary), sort_keys=True))
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError):
        sys.exit("Fixed-zone schedule comparison unavailable or mismatched")
