"""Compare pinned literal npm replacement manifest previews without writes."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

from best_practices_oracle import equal
from compare import REVISION, load, require
from group_merge_oracle import BASE, invoke
from public_replacements_oracle import catalog,node,digest

# Actual catalog rules exercise target range and replacement approach.
SAMPLES=[
    ("runtime-inrange","dependencies","faker","^5.0.0","5.4.0",{},"preview"),
    ("runtime-outside-tilde","dependencies","faker","~5.6.0","5.6.1",{},"preview"),
    ("root-bump","dependencies","faker","^5.0.0","5.4.0",{"rangeStrategy":"bump"},"preview"),
    ("dev-pin","devDependencies","@material-ui/core","^4.12.0","4.12.4",{},"preview"),
    ("alias-approach","dependencies","faker","^5.0.0","5.4.0",{"replacementApproach":"alias"},"preview"),
    ("existing-alias-replace","dependencies","local-faker","npm:faker@^5.0.0","5.4.0",{},"held_existing_alias"),
    ("existing-alias-alias","dependencies","local-faker","npm:faker@^5.0.0","5.4.0",{"replacementApproach":"alias"},"held_existing_alias"),
    ("self-alias","dependencies","faker","npm:faker@^5.0.0","5.4.0",{},"held_existing_alias"),
    ("destination-collision","dependencies","faker","^5.0.0","5.4.0",{},"held_collision"),
    ("versionless","dependencies","framer-motion","^11.11.12","11.12.0",{},"held_missing_version"),
    ("exact-selector-range","dependencies","xlsx","^0.18.0","0.18.8",{},"preview"),
    ("peer-widen","peerDependencies","@material-ui/core","^4.12.0","4.12.4",{},"held_unsupported_range"),
    ("metadata","dependencies","faker","^5.0.0","5.4.0",{},"held_unsupported_manifest"),
    ("crlf","dependencies","faker","^5.0.0","5.4.0",{"rangeStrategy":"bump"},"preview"),
]

PROBE=r"""
import {readFileSync} from 'node:fs';
import {getConfig} from './lib/config/defaults.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {determineNewReplacementName,determineNewReplacementValue} from './lib/workers/repository/process/lookup/utils.ts';
import {updateDependency} from './lib/modules/manager/npm/update/dependency/index.ts';
import {getRangeStrategy} from './lib/modules/manager/index.ts';
const rows=[];
for (const sample of JSON.parse(readFileSync(0,'utf8'))) {
  const original=JSON.parse(sample.raw);
  const {config:resolved}=await resolveConfigPresets(original);
  const config=mergeChildConfig(getConfig(),resolved);
  const deps=extractPackageJson(JSON.parse(sample.manifest),'package.json').deps;
  deps.forEach(normalizeDepNames);
  const matching=deps.filter(d=>d.depName===sample.name&&d.depType===sample.section);
  if(matching.length!==1)throw Error('ambiguous declaration');
  const [dep]=matching;
  if(dep.skipReason||dep.datasource!=='npm')throw Error('unsupported declaration');
  const policy=await applyPackageRules({...config,...dep,manager:'npm',packageFile:'package.json',versioning:'npm',
    currentVersion:sample.observed,lockedVersion:sample.observed});
  if(!policy.replacementName)throw Error('missing replacement');
  const name=determineNewReplacementName(policy);
  const value=determineNewReplacementValue(policy);
  const upgrade={...policy,newName:name,newValue:value,updateType:'replacement'};
  const candidate=updateDependency({fileContent:sample.manifest,packageFile:'package.json',upgrade});
  rows.push({original,dep_name:dep.depName,package_name:dep.packageName,current:dep.currentValue,alias:!!dep.npmPackageAlias,
    replacement_name:name,replacement_version:policy.replacementVersion??null,new_value:value,
    range:getRangeStrategy(policy),approach:policy.replacementApproach,candidate});
}
console.log(JSON.stringify({rows}));
"""


def cases():
    result=[]
    for label,section,name,current,observed,options,outcome in SAMPLES:
        deps={name:current}
        if label=="destination-collision":
            deps["@faker-js/faker"]="1.0.0"
        manifest={"name":"project",section:deps,"scripts":{"lint":"check"}}
        if label=="metadata":
            manifest["dependenciesMeta"]={"faker":{"built":False}}
        raw=json.dumps(dict(extends=["config:best-practices"],**options))
        text=json.dumps(manifest,indent=2)+"\n"
        if label=="crlf":
            text=text.replace("\n","\r\n")
        result.append(dict(id=label,section=section,name=name,current=current,observed=observed,raw=raw,
                           manifest=text,outcome=outcome))
    return result


def validate(sample,row):
    equal(row["dep_name"],sample["name"])
    if sample["current"].startswith("npm:"):
        package,current=sample["current"][4:].rsplit("@",1)
    else:
        package,current=sample["name"],sample["current"]
    equal(row["package_name"],package)
    equal(row["current"],current)
    equal(row["alias"],sample["current"].startswith("npm:"))
    require(row["approach"] in ("alias","replace"))
    if sample["id"]=="dev-pin":
        equal([row["range"],row["new_value"]],["pin","^5.0.0"])
    elif sample["id"]=="runtime-outside-tilde":
        equal([row["range"],row["new_value"]],["update-lockfile","~5.5.0"])
    elif sample["id"]=="destination-collision":
        equal(row["candidate"],None)
    elif sample["id"]=="versionless":
        equal(row["replacement_version"],None)
        equal(row["new_value"],sample["current"])
    elif sample["id"]=="existing-alias-replace":
        actual=json.loads(row["candidate"])[sample["section"]]
        equal(actual,{"@faker-js/faker":"npm:faker@^5.0.0"})
    elif sample["id"]=="existing-alias-alias":
        actual=json.loads(row["candidate"])[sample["section"]]
        equal(actual,{"local-faker":"npm:@faker-js/faker@npm:faker@^5.0.0"})
    observation=dict(dep_type=sample["section"],dep_name=sample["name"],package_name=package,
                     current=current,current_version=sample["observed"])
    return observation


def expected(sample,row):
    candidate=None
    if sample["outcome"]=="preview":
        require(row["replacement_version"] is not None and row["candidate"] is not None)
        candidate=dict(replacement_name=row["replacement_name"],replacement_version=row["replacement_version"],
                       approach=row["approach"],declared_value=row["new_value"],manifest=row["candidate"],
                       manifest_sha256=digest(row["candidate"]))
    return dict(schema=1,full_config_supported=False,expected_base=BASE,original_manifest_sha256=digest(sample["manifest"]),
                outcome=sample["outcome"],ordinary_held=True,candidate=candidate,artifact_complete=False,executable=False)


def compare_one(binary,sample,row,raw_catalog):
    observation=validate(sample,row)
    migration=subprocess.run([binary,"migrate"],input=sample["raw"].encode(),env={},capture_output=True,timeout=15,check=True)
    require(not migration.stderr)
    equal(load(migration.stdout),row["original"])
    for config in (sample["raw"],migration.stdout.decode()):
        request=dict(schema=1,base=BASE,profile=dict(base=BASE,config=config,config_sha256=digest(config),
                      manifest=sample["manifest"],manifest_sha256=digest(sample["manifest"])),catalog=raw_catalog,
                      observed=dict(base=BASE,declarations=[observation]))
        equal(invoke(binary,"preview-best-practices-replacement-manifest",request),expected(sample,row))
    return 2


def compare(root,binary):
    raw,_=catalog(root)
    profiles=cases()
    rows=node(root,PROBE,profiles)["rows"]
    checks=sum(compare_one(binary,case,row,raw) for case,row in zip(profiles,rows,strict=True))
    return dict(revision=REVISION,profiles=len(profiles),manifest_comparisons=checks,
                intentional_holds=2*sum(case["outcome"]!="preview" for case in profiles),
                writes=0,different=0)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--binary",type=Path,required=True)
    args=parser.parse_args()
    try:
        print(json.dumps(compare(args.root,args.binary.resolve(strict=True)),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):
        sys.exit("Pinned npm replacement manifest comparison failed or unavailable")
