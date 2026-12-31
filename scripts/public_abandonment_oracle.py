"""Compare pinned abandonment metadata and threshold precedence."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

from compare import REVISION,load,require
from best_practices_oracle import equal
from group_merge_oracle import BASE,invoke
from public_lifecycle_profile_oracle import read_cases
from public_replacements_oracle import node,digest
from groups_oracle import verify

YEAR=31_557_600_000
NOW=1_700_000_000_000
SYNTHETIC=[
    ("default",{}),("root2",{"abandonmentThreshold":"2 years"}),
    ("root-null",{"abandonmentThreshold":None}),
    ("rule2",{"packageRules":[{"matchPackageNames":["widget"],"abandonmentThreshold":"2 years"}]}),
    ("rule-null",{"packageRules":[{"matchPackageNames":["lodash"],"abandonmentThreshold":None}]}),
    ("alias-rule",{"packageRules":[{"matchDepNames":["alias"],"abandonmentThreshold":"5 days"}]}),
    ("rule-zero",{"packageRules":[{"matchPackageNames":["widget"],"abandonmentThreshold":"0 days"}]}),
]
PROBE=r"""
import json5 from 'json5';
import {Settings,DateTime} from 'luxon';
import {getConfig} from './lib/config/defaults.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {calculateAbandonment} from './lib/workers/repository/process/lookup/abandonment.ts';
import {toMs} from './lib/util/pretty-time.ts';
let input='';
process.stdin.setEncoding('utf8');
for await(const part of process.stdin)input+=part;
const cases=JSON.parse(input);
const rows=[];
for(const sample of cases){
  Settings.now=()=>sample.now;
  const original=json5.parse(sample.raw);
  const {config:resolved}=await resolveConfigPresets(original);
  const config=mergeChildConfig(getConfig(),resolved);
  const deps=extractPackageJson(JSON.parse(sample.manifest),'package.json').deps;
  deps.forEach(normalizeDepNames);
  const facts=[];
  for(const item of sample.declarations){
    const matches=deps.filter(d=>d.depName===item.dep_name&&d.depType===item.dep_type&&d.packageName===item.package_name&&d.currentValue===item.current);
    if(matches.length!==1||matches[0].skipReason||matches[0].datasource!=='npm')throw Error('ineligible declaration');
    const policy=await applyPackageRules({...config,...matches[0],manager:'npm',packageFile:'package.json',versioning:'npm'});
    const threshold=policy.abandonmentThreshold?toMs(policy.abandonmentThreshold)||null:null;
    const span=threshold??31557600000;
    const times=[null,sample.now+1,sample.now-span+1,sample.now-span,sample.now-span-1];
    const observations=times.map(millis=>{
      const releaseResult={releases:[{version:'1.0.0'}]};
      if(millis!==null)releaseResult.mostRecentTimestamp=DateTime.fromMillis(millis,{zone:'utc'}).toISO();
      const out=calculateAbandonment(releaseResult,policy);
      return {most_recent_ms:millis,is_abandoned:out.isAbandoned??null};
    });
    facts.push({threshold_ms:threshold,observations});
  }
  rows.push({original,facts});
}
console.log(JSON.stringify({rows}));
"""


def declarations(manifest):
    value=json.loads(manifest)
    members=[]
    for section in ("dependencies","devDependencies","optionalDependencies","peerDependencies"):
        for name,declared in value.get(section,{}).items():
            if declared.startswith("npm:"):
                package,current=declared[4:].rsplit("@",1)
            else:
                package,current=name,declared
            members.append(dict(dep_type=section,dep_name=name,package_name=package,current=current))
    return members


def cases(public):
    result=[]
    for case in read_cases(public):
        result.append(dict(case,id=case["project"],declarations=declarations(case["manifest"]),now=NOW))
    manifest=json.dumps({"dependencies":{"widget":"1.0.0","@types/eslint":"1.0.0",
       "eslint-plugin-no-only-tests":"1.0.0","lodash":"1.0.0","alias":"npm:lodash@^1.0.0"}})
    for label,options in SYNTHETIC:
        raw=json.dumps(dict(extends=["config:best-practices"],**options))
        result.append(dict(id=label,raw=raw,manifest=manifest,declarations=declarations(manifest),now=NOW))
    return result


def expected_threshold(case,item):
    name=item["package_name"]
    label=case["id"]
    if label=="rule2" and name=="widget":return 2*YEAR
    if label=="rule-null" and name=="lodash":return None
    if label=="alias-rule" and item["dep_name"]=="alias":return 5*86_400_000
    if label=="rule-zero" and name=="widget":return None
    if name.startswith("@types/"):return None
    if name=="eslint-plugin-no-only-tests":return 5*YEAR
    if name=="lodash":return 6*YEAR
    return YEAR


def decision(threshold,latest,now,reference):
    if threshold is None:
        status,is_abandoned="disabled",None
    elif latest is None:
        status,is_abandoned="missing_timestamp",None
    else:
        is_abandoned=now-latest>threshold
        status="abandoned" if is_abandoned else "not_abandoned"
    equal(is_abandoned,reference)
    return dict(threshold_ms=threshold,status=status,is_abandoned=is_abandoned,
                future_timestamp=latest is not None and latest>now)


def validate(case,row):
    require(len(case["declarations"])==len(row["facts"]))
    profiles=[]
    for index in range(5):
        observed=[]
        decisions=[]
        for member,fact in zip(case["declarations"],row["facts"],strict=True):
            equal(fact["threshold_ms"],expected_threshold(case,member))
            require(len(fact["observations"])==5)
            span=fact["threshold_ms"] or YEAR
            timestamp=[None,NOW+1,NOW-span+1,NOW-span,NOW-span-1][index]
            obs=fact["observations"][index]
            equal(obs["most_recent_ms"],timestamp)
            observed.append(dict(member,most_recent_ms=timestamp))
            decisions.append(decision(fact["threshold_ms"],timestamp,NOW,obs["is_abandoned"]))
        profiles.append((observed,decisions))
    return profiles


def compare_one(binary,case,row):
    profiles=validate(case,row)
    migration=subprocess.run([binary,"migrate"],input=case["raw"].encode(),env={},capture_output=True,timeout=15,check=True)
    require(not migration.stderr)
    equal(load(migration.stdout),row["original"])
    for config in (case["raw"],migration.stdout.decode()):
        for members,decisions in profiles:
            state=dict(schema=1,base=BASE,profile=dict(base=BASE,config=config,config_sha256=digest(config),
                manifest=case["manifest"],manifest_sha256=digest(case["manifest"])),
                observed=dict(base=BASE,now_ms=NOW,declarations=members))
            expected=dict(schema=1,full_config_supported=False,expected_base=BASE,checked=len(members),
                          decisions=decisions,dashboard_write=False,executable=False)
            equal(invoke(binary,"inspect-best-practices-abandonment",state),expected)
    return len(case["declarations"])*10


def compare(root,binary,public):
    verify(root)
    profiles=cases(public)
    rows=node(root,PROBE,profiles)["rows"]
    checked=sum(compare_one(binary,case,row) for case,row in zip(profiles,rows,strict=True))
    return dict(revision=REVISION,public_configs=2,synthetic_configs=len(SYNTHETIC),
                metadata_decisions=checked,dashboard_writes=0,different=0)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--binary",type=Path,required=True)
    parser.add_argument("--public",type=Path,required=True)
    args=parser.parse_args()
    try:
        print(json.dumps(compare(args.root,args.binary.resolve(strict=True),args.public),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):
        sys.exit("Pinned abandonment metadata comparison failed or unavailable")
