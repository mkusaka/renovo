#!/usr/bin/env python3
"""Replay pinned Renovate UTC schedule decisions in one plan per instant."""
import argparse
from datetime import datetime
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, normalize, require
from groups_oracle import verify


REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/schedules/utc.reference.json"
SCHEDULES = (
    "monthly", "every month", "on the first day of the month",
    "every weekday", "every weekend", "on monday", "before 4am on mondays",
    "before 4am every friday", "before 5am every weekend", "after 10pm on every weekday",
    "after 9am and before 5pm every weekday", "after 10pm and before 5am every weekday",
    "before 5am and after 10pm every weekday", "after 10pm and before 5am on friday",
    "after 10:00pm and before 5:00am", "after 11pm every day",
    "after 12am", "before 12am", "before 12pm", "after 12pm",
    "* 1 1-7 FEB MON", "* 1 * FEB MON#1", "* 1 * * FRI#L", "* 1 L * *",
)
INSTANTS = [
    "2024-01-01T" + time + "Z" for time in (
        "00:00:00", "03:59:59", "04:00:00", "04:59:59", "05:00:00",
        "08:59:59", "09:00:00", "11:59:59", "12:00:00", "16:59:59",
        "17:00:00", "21:59:59", "22:00:00", "22:59:59", "23:00:00",
    )
] + [
    "2024-01-05T03:59:59Z", "2024-01-05T22:00:00Z", "2024-01-06T00:00:00Z",
    "2024-01-07T05:00:00Z", "2024-02-05T01:59:59Z", "2024-02-05T02:00:00Z",
    "2024-02-23T01:00:00Z", "2024-02-28T01:00:00Z", "2024-02-29T01:00:00Z",
]
PROBE = """
import { readFileSync } from 'node:fs';
import { Settings } from 'luxon';
import { migrateConfig } from './lib/config/migration.ts';
import { hasValidSchedule, isScheduledNow } from './lib/workers/repository/update/branch/schedule.ts';
const {schedules, instants} = JSON.parse(readFileSync(0, 'utf8'));
const results = {};
for (const expr of schedules) {
  const {schedule} = migrateConfig({schedule:[expr]}).migratedConfig;
  if (!schedule?.length || !hasValidSchedule(schedule)[0]) throw Error('Unexpected schedule');
  results[expr] = instants.map(when => {
    Settings.now = () => Date.parse(when);
    return isScheduledNow({schedule,timezone:'UTC'}) ? '1' : '0';
  }).join('');
}
console.log(JSON.stringify({results}));
"""


def validate(report):
    require(set(report) == {"revision", "instants", "results"})
    require(report["revision"] == REVISION and report["instants"] == INSTANTS)
    results = report["results"]
    require(isinstance(results, dict) and set(results) == set(SCHEDULES))
    for bits in results.values():
        require(isinstance(bits, str) and len(bits) == len(INSTANTS) and set(bits) <= {"0", "1"})


def capture(root):
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(dict(schedules=SCHEDULES, instants=INSTANTS)).encode(),
        capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true",
             "LOG_LEVEL": "fatal", "TZ": "UTC"},
    )
    report = dict(revision=REVISION, instants=INSTANTS, results=load(proc.stdout)["results"])
    validate(report)
    return report


def snapshot(when):
    names = [f"window-{i}" for i in range(len(SCHEDULES))]
    rules = [{"matchPackageNames": [name], "schedule": [text]}
             for name, text in zip(names, SCHEDULES, strict=True)]
    return json.dumps({
        "files": {"package.json": json.dumps({"dependencies": dict.fromkeys(names, "1.0.0")})},
        "config": json.dumps({"timezone": "UTC", "groupName": "batch", "packageRules": rules}),
        "releases": {f"npm:{name}": ["1.1.0"] for name in names},
        "time": {"now": int(datetime.fromisoformat(when).timestamp())},
    }).encode()


def difference(report, index, plan):
    require(plan["dependencies"] == len(SCHEDULES))
    groups, warnings = normalize(plan, reference=False)
    require(not warnings and groups.total() <= 1)
    actual = set()
    for name, rows in groups:
        require(name == "batch")
        for manager, source, package, current, file, target in rows:
            require((manager, source, current, file, target) ==
                    ("npm", "npm", "1.0.0", "package.json", "1.1.0"))
            require(package not in actual)
            actual.add(package)
    expected = {f"window-{i}" for i, text in enumerate(SCHEDULES)
                if report["results"][text][index] == "1"}
    return len(actual ^ expected)


def replay(report, binary):
    validate(report)
    changed = 0
    for i, when in enumerate(INSTANTS):
        proc = subprocess.run([binary, "plan"], input=snapshot(when), env={},
                              capture_output=True, timeout=30, check=True)
        require(not proc.stderr)
        changed += difference(report, i, load(proc.stdout))
    print(f"UTC schedule decisions: {len(SCHEDULES) * len(INSTANTS)}, different={changed}")
    return int(changed != 0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--capture", type=Path, help="Prepared pinned Renovate root")
    source.add_argument("--reference", type=Path, default=REFERENCE)
    parser.add_argument("--binary", default="target/debug/renovo")
    args = parser.parse_args()
    try:
        if args.capture:
            print(json.dumps(capture(args.capture.resolve()), indent=2))
            return 0
        return replay(load(args.reference.read_bytes()), args.binary)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        print("Invalid UTC schedule capture or comparison failed.", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
