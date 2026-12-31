"""Pinned source most-recent-release metadata controls, never a registry lookup."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, require
from groups_oracle import verify

NOW = 1798761600000
YEAR = 31557600000
DAY = 86400000
MILLENNIUM = 946684800000
OLD = NOW - YEAR - 10
RECENT = NOW - 10000


def release(version,timestamp=None,deprecated=False):
    return dict(version=version,timestamp=timestamp,deprecated=deprecated)


def cases():
    return [
        ("highest_old", "npm",[release("1.0.0",OLD-1),release("2.0.0",OLD)],None,OLD,True),
        ("lower_newer", "npm",[release("1.0.0",RECENT),release("2.0.0",OLD)],None,None,None),
        ("highest_deprecated", "npm",[release("1.0.0",OLD-1),release("2.0.0",OLD,True)],None,None,None),
        ("highest_missing", "npm",[release("1.0.0",OLD),release("2.0.0")],None,None,None),
        ("invalid_version_newer_timestamp", "npm",[release("invalid-version",RECENT),release("2.0.0",OLD)],None,None,None),
        ("invalid_timestamp_lower", "npm",[release("1.0.0","invalid-timestamp"),release("2.0.0",OLD)],None,OLD,True),
        ("duplicate_highest_older_first", "npm",[release("2.0.0",OLD),release("2.0.0",RECENT)],None,None,None),
        ("duplicate_highest_newer_first", "npm",[release("2.0.0",RECENT),release("2.0.0",OLD)],None,RECENT,False),
        ("provided_preserved_lower_newer", "npm",[release("1.0.0",RECENT),release("2.0.0",OLD)],OLD-100,OLD-100,True),
        ("provided_preserved_deprecated", "npm",[release("2.0.0",RECENT,True)],OLD,OLD,True),
        ("provided_overwritten", "npm",[release("2.0.0",RECENT)],OLD,RECENT,False),
        ("all_invalid_preserves_provided", "npm",[release("invalid-version",RECENT)],OLD,OLD,True),
        ("empty", "npm",[],None,None,None),
        ("millennium_exact_invalid", "npm",[release("2.0.0",MILLENNIUM)],None,None,None),
        ("millennium_plus_one", "npm",[release("2.0.0",MILLENNIUM+1)],None,MILLENNIUM+1,True),
        ("tomorrow_exact_invalid", "npm",[release("2.0.0",NOW+DAY)],None,None,None),
        ("tomorrow_minus_one", "npm",[release("2.0.0",NOW+DAY-1)],None,NOW+DAY-1,False),
        ("abandonment_equal", "npm",[release("2.0.0",NOW-YEAR)],None,NOW-YEAR,False),
        ("abandonment_older_one", "npm",[release("2.0.0",NOW-YEAR-1)],None,NOW-YEAR-1,True),
        ("abandonment_younger_one", "npm",[release("2.0.0",NOW-YEAR+1)],None,NOW-YEAR+1,False),
        ("highest_prerelease", "npm",[release("2.0.0",OLD),release("3.0.0-alpha.1",RECENT)],None,RECENT,False),
        ("node_not_yet_lts_highest", "node",[release("26.6.12",OLD),release("27.0.0",RECENT)],None,RECENT,False),
        ("provided_future_without_derived", "npm",[],NOW+2*DAY,NOW+2*DAY,False),
    ]


PROBE=r"""
import {readFileSync} from 'node:fs';
import {Settings} from 'luxon';
import {mock} from 'node:test';
import npm from './lib/modules/versioning/npm/index.ts';
import node from './lib/modules/versioning/node/index.ts';
import {calculateMostRecentTimestamp} from './lib/workers/repository/process/lookup/timestamps.ts';
import {calculateAbandonment} from './lib/workers/repository/process/lookup/abandonment.ts';
import * as memCache from './lib/util/cache/memory/index.ts';
const {now,cases}=JSON.parse(readFileSync(0,'utf8'));
Settings.defaultZone='utc';Settings.now=()=>now;mock.timers.enable({apis:['Date'],now});
const iso=ts=>typeof ts==='number'?new Date(ts).toISOString():ts??undefined;
const rows=[];
for(const [id,mode,releases,provided] of cases){
  memCache.init();
  const data={releases:releases.map(r=>({version:r.version,releaseTimestamp:iso(r.timestamp),isDeprecated:r.deprecated})),
              ...(provided===null?{}:{mostRecentTimestamp:iso(provided)})};
  const timestamped=calculateMostRecentTimestamp(mode==='node'?node:npm,data);
  const checked=calculateAbandonment(timestamped,{packageName:mode==='node'?'@types/node':'tool',datasource:'npm',abandonmentThreshold:'1 year'});
  rows.push({id,most_recent_ms:checked.mostRecentTimestamp?Date.parse(checked.mostRecentTimestamp):null,
             abandoned:checked.isAbandoned??null});
  memCache.reset();
}
console.log(JSON.stringify({rows}));
"""


def capture(root):
    verify(root)
    inputs=cases()
    proc=subprocess.run(["node","--permission","--allow-fs-read=.","--input-type=module","-e",PROBE],cwd=root,
        env={"PATH":os.environ["PATH"],"TZ":"UTC","LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true"},
        input=json.dumps(dict(now=NOW,cases=inputs)).encode(),capture_output=True,check=True,timeout=90)
    result=load(proc.stdout)["rows"]
    require(result==[dict(id=case[0],most_recent_ms=case[-2],abandoned=case[-1]) for case in inputs])
    return dict(revision=REVISION,scenarios=len(result),derived_or_provided=sum(r["most_recent_ms"] is not None for r in result),
        no_timestamp=sum(r["most_recent_ms"] is None for r in result),source_abandoned=sum(r["abandoned"] is True for r in result),
        source_not_abandoned=sum(r["abandoned"] is False for r in result),native_checked=False,synthetic_finite_metadata=True)


def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument("root",type=Path);args=parser.parse_args()
    try:print(json.dumps(capture(args.root),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit("fixed source timestamp derivation comparison failed")

if __name__=="__main__":main()
