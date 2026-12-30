#!/usr/bin/env python3
"""Check fixed offsets or regional timezone transitions with pinned Renovate."""
import argparse
from datetime import datetime, timedelta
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

# Exercise the repeated or missing local hour with whole-hour expressions
# and weekday ranges. Retain the historical fixed-offset comparison unchanged.
REGIONAL_WINDOWS = WINDOWS + (
    "after 01:00 and before 02:00 on sun through tue",
    "after 02:00 and before 03:00 on Sunday to Monday",
    "after 22:00 and before 05:00 on Monday through Friday",
    "after 09:00pm on sun through thu",
    "after 00:00 and before 04:00 on sun to mon",
    "before 05:00 and after 21:00 on Fri to Sat",
    "at 1am on sunday", "at 2am on sunday", "at 3am on sunday",
)

# UTC boundaries, including the repeated hour, skipped hour, a 30-minute
# transition, and midnight in zones with fractional-hour offsets. Dates
# evaluate existing IANA rules and do not define the offsets themselves.
REGIONAL = {
    "America/New_York": ("2024-03-10T07:00Z", "2024-11-03T06:00Z"),
    "America/Los_Angeles": ("2024-03-10T10:00Z", "2024-11-03T09:00Z"),
    "America/Santiago": ("2024-09-08T04:00Z",),
    "Europe/Berlin": ("2024-03-31T01:00Z", "2024-10-27T01:00Z"),
    "Europe/London": ("2024-03-31T01:00Z", "2024-10-27T01:00Z"),
    "Australia/Lord_Howe": ("2024-04-06T15:00Z", "2024-10-05T15:30Z"),
    "Australia/Sydney": ("2024-04-06T16:00Z", "2024-10-05T16:00Z"),
    "Pacific/Auckland": ("2024-04-06T14:00Z", "2024-09-28T14:00Z"),
    "Asia/Tokyo": ("2024-02-29T15:00Z",),
    "Asia/Kathmandu": ("2024-02-29T18:15Z",),
    "Asia/Kolkata": ("2024-02-29T18:30Z",),
    "Africa/Casablanca": ("2024-03-10T02:00Z", "2024-04-14T02:00Z"),
    "Antarctica/Troll": ("2024-03-31T01:00Z", "2024-10-27T01:00Z"),
    "Arctic/Longyearbyen": ("2024-10-27T01:00Z",),
    "Atlantic/Azores": ("2024-03-31T01:00Z",),
    "Indian/Maldives": ("2024-02-29T19:00Z",),
}


def regional_instants():
    return {
        name: [(datetime.fromisoformat(t) + timedelta(seconds=offset)).isoformat()
               for t in boundaries for offset in (-3600, -1, 0, 1, 1799, 1800, 3599, 3600)]
        for name, boundaries in REGIONAL.items()
    }

# A real hour separates the two identical wall times. Hold a two-member
# group before the age cutoff, and permit it on the second occurrence only.
FOLDS = {
    "America/New_York": ("at 1am on sunday", "2024-11-03T05:00:00Z"),
    "Europe/Berlin": ("at 2am on sunday", "2024-10-27T00:00:00Z"),
}


def fold_inputs():
    return {zone: dict(index=REGIONAL_WINDOWS.index(window), published=first)
            for zone, (window, first) in FOLDS.items()}


PROBE = r"""
import {readFileSync} from 'node:fs';
import {Settings} from 'luxon';
import {mock} from 'node:test';
import {checkMinimumReleaseAge} from './lib/util/minimum-release-age.ts';
import {migrateConfig} from './lib/config/migration.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {hasValidTimezone,hasValidSchedule,isScheduledNow} from './lib/workers/repository/update/branch/schedule.ts';
const {zones,instants,windows,folds}=JSON.parse(readFileSync(0,'utf8'));
const schedules=windows.map(text=>{
  const {schedule}=migrateConfig({schedule:[text]}).migratedConfig;
  if(!schedule?.length || !hasValidSchedule(schedule)[0]) throw Error('Invalid window');
  return schedule;
});
const result={};
for(const name of zones) {
  const {config:{timezone}}=await resolveConfigPresets({extends:[':timezone('+name+')']});
  if(timezone!==name||!hasValidTimezone(timezone)[0]) throw Error('Invalid zone');
  result[name]=instants[name].map(when=>{
    Settings.now=()=>Date.parse(when);
    return schedules.map(schedule=>isScheduledNow({timezone,schedule})?'1':'0').join('');
  });
}
const eligible={};
for(const [zone,{published,index}] of Object.entries(folds)){
  const start=Date.parse(published);
  mock.timers.enable({apis:['Date'],now:start});
  try {
    eligible[zone]=[0,3599,3600,3601].map(seconds=>{
      mock.timers.setTime(start+seconds*1000);
      Settings.now=()=>Date.now();
      const age=checkMinimumReleaseAge({minimumReleaseAge:'1 hour',minimumReleaseAgeBuffer:null},published);
      return !age.isPending && isScheduledNow({timezone:zone,schedule:schedules[index]});
    });
  } finally {
    mock.timers.reset();
  }
}
console.log(JSON.stringify({result,eligible}));
"""


def check_folds(binary, eligible):
    require(set(eligible) == set(FOLDS))
    files = {"package.json": json.dumps(dict(private=True, workspaces=["api", "web"]))}
    for member in ("api", "web"):
        files[f"{member}/package.json"] = json.dumps(dict(name=member, dependencies=dict(demo="1.0.0")))
    for zone, (window, first) in FOLDS.items():
        require(eligible[zone] == [False, False, True, False])
        start = int(datetime.fromisoformat(first).timestamp())
        config = dict(timezone=zone, schedule=[window], groupName="batch", minimumGroupSize=2,
                      minimumReleaseAge="1 hour", minimumReleaseAgeBuffer=None)
        for seconds, ready in zip((0, 3599, 3600, 3601), eligible[zone], strict=True):
            clock = dict(now=start+seconds, published={"npm:demo": {"1.0.1": start}})
            snapshot = dict(files=files, releases={"npm:demo": ["1.0.1"]}, config=json.dumps(config), time=clock)
            proc = subprocess.run([binary, "plan"], input=json.dumps(snapshot).encode(),
                                  env={}, capture_output=True, check=True, timeout=30)
            report = load(proc.stdout)
            groups, warnings = normalize(report, reference=False, require_checked_files=True)
            rows = tuple(("npm", "npm", "demo", "1.0.0", path, "1.0.1")
                         for path in ("api/package.json", "web/package.json"))
            require(not proc.stderr and report["dependencies"] == 2 and not warnings)
            require(groups == ({("batch", rows): 1} if ready else {}))
    return sum(map(len, eligible.values()))


def compare(root, binary, regional=False):
    verify(root)
    instants = regional_instants() if regional else dict.fromkeys(ZONES, INSTANTS)
    windows = REGIONAL_WINDOWS if regional else WINDOWS
    payload = json.dumps(dict(zones=list(instants), instants=instants, windows=windows,
                              folds=fold_inputs() if regional else {}))
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=payload.encode(), capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "TZ": "UTC", "LOG_LEVEL": "fatal",
             "RENOVATE_X_IGNORE_RE2": "true"},
    )
    data = load(proc.stdout)
    observed = data["result"]
    fold_checks = check_folds(binary, data["eligible"]) if regional else 0
    require(set(observed) == set(instants))
    names = [f"window-{i}" for i in range(len(windows))]
    rules = [{"matchPackageNames": [name], "schedule": [text]}
             for name, text in zip(names, windows, strict=True)]
    snapshot = {
        "files": {"package.json": json.dumps({"dependencies": dict.fromkeys(names, "1.0.0")})},
        "releases": {"npm:" + name: ["1.1.0"] for name in names},
    }
    for zone, times in instants.items():
        for index, (when, bits) in enumerate(zip(times, observed[zone], strict=True)):
            require(len(bits) == len(windows) and set(bits) <= {"0", "1"})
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
    count = sum(map(len, instants.values()))
    report = {"revision": REVISION, "zones": len(instants), "zone_instants": count,
              "decisions": count * len(windows), "different": 0}
    if regional:
        report["fold_checks"] = fold_checks
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/debug/renovo")
    parser.add_argument("--regional", action="store_true")
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary, args.regional), sort_keys=True))
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError):
        sys.exit("Timezone schedule comparison unavailable or mismatched")
