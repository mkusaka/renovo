#!/usr/bin/env python3
"""Compare repository-level lock file maintenance windows without running a package manager."""
import argparse
from datetime import datetime
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, require
from groups_oracle import verify
from public_corpus import read_files

ROOT = Path(__file__).resolve().parents[1]
WEEKLY = ":maintainLockFilesWeekly"
MONTHLY = ":maintainLockFilesMonthly"
DISABLED = ":maintainLockFilesDisabled"
BEST = "config:best-practices"
PROFILES = (
    {},
    {"lockFileMaintenance": {"enabled": True}},
    {"extends": [WEEKLY]},
    {"extends": [MONTHLY]},
    {"extends": [MONTHLY, WEEKLY]},
    {"extends": [WEEKLY, MONTHLY]},
    {"extends": [MONTHLY, DISABLED], "lockFileMaintenance": {"enabled": True}},
    {"extends": [BEST, DISABLED]},
    {"extends": [BEST], "lockFileMaintenance": {"enabled": False}},
    {"extends": [BEST], "lockFileMaintenance": {"schedule": []}},
    {"extends": [BEST], "lockFileMaintenance": {"schedule": ["on friday"]}},
    {"lockFileMaintenance": {"enabled": True, "extends": ["schedule:monthly"]}},
    {"extends": [WEEKLY], "lockFileMaintenance": {"extends": ["schedule:monthly"]}},
    {"extends": [WEEKLY], "timezone": "Asia/Tokyo"},
)
# Only these two hash-bound public configurations may be replayed. Both have
# no explicit schedule, timezone or nested maintenance settings. Never send
# arbitrary repository regex or executable configuration to the reference.
PUBLIC = {
    "pi-speed-mode": ([BEST], 6),
    "eslint-plugin-with-tsc-error": ([BEST, "group:allNonMajor", "group:definitelyTyped"], 7),
}
INSTANTS = [
    "2023-12-31T14:59:59Z", "2023-12-31T15:00:00Z", "2023-12-31T19:00:00Z",
    "2023-12-31T23:59:59Z", "2024-01-01T00:00:00Z", "2024-01-01T03:59:59Z",
    "2024-01-01T04:00:00Z", "2024-01-05T01:00:00Z", "2024-01-08T01:00:00Z",
    "2024-02-01T01:00:00Z",
]
PROBE = """
import {readFileSync} from 'node:fs';
import {Settings} from 'luxon';
import {getConfig} from './lib/config/defaults.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {isScheduledNow} from './lib/workers/repository/update/branch/schedule.ts';
const {profiles,instants}=JSON.parse(readFileSync(0,'utf8'));
const results=[];
for (const profile of profiles) {
  const resolved=await resolveConfigPresets(profile);
  const config=mergeChildConfig(getConfig(),resolved.config);
  const {enabled,schedule}=config.lockFileMaintenance;
  if(typeof enabled!=='boolean'||!Array.isArray(schedule)) throw Error('Unexpected defaults');
  results.push(instants.map(when=>{
    Settings.now=()=>Date.parse(when);
    if (!enabled) return 'disabled';
    return isScheduledNow({schedule,timezone:config.timezone??'UTC'})?'inside_window':'outside_window';
  }));
}
console.log(JSON.stringify({results}));
"""


def compare(root, binary, public):
    verify(root)
    profiles = list(PROFILES)
    inputs = [(json.dumps(profile), 0) for profile in profiles]
    corpus = load((ROOT / "fixtures/public-corpus.json").read_bytes())
    for name, (presets, count) in PUBLIC.items():
        profile = {"extends": presets}
        profiles.append(profile)
        if public:
            files = read_files(public / name, corpus[name]["files"])
            inputs.append((files["renovate.json5"], count))
        else:
            inputs.append((json.dumps(profile), 0))

    probe = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(dict(profiles=profiles, instants=INSTANTS)).encode(),
        env={"PATH": os.environ["PATH"], "TZ": "UTC", "RENOVATE_X_IGNORE_RE2": "true",
             "LOG_LEVEL": "fatal"}, capture_output=True, timeout=300, check=True,
    )
    observed = load(probe.stdout)["results"]
    require({v for row in observed for v in row} == {"disabled", "inside_window", "outside_window"})
    for (source, count), row in zip(inputs, observed, strict=True):
        for when, expected in zip(INSTANTS, row, strict=True):
            stamp = str(int(datetime.fromisoformat(when).timestamp()))
            proc = subprocess.run([binary, "inspect-maintenance", stamp], input=source.encode(),
                                  capture_output=True, check=True, timeout=15, env={})
            require(not proc.stderr and load(proc.stdout) == {
                "maintenance_window": expected, "other_root_fields": count,
            })
    return dict(revision=REVISION, profiles=len(inputs), public_configs=len(PUBLIC) if public else 0,
                decisions=len(inputs)*len(INSTANTS), different=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/debug/renovo")
    parser.add_argument("--public", type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary, args.public), sort_keys=True))
    except (OSError, KeyError, ValueError, TypeError, subprocess.SubprocessError):
        sys.exit("Maintenance window check failed or unavailable")
