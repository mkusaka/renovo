"""Compare read-only native commit tables with fixed Renovate branch messages."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from best_practices_oracle import ESLINT, equal
from compare import REVISION, load, require
from groups_oracle import verify
from public_lifecycle_profile_oracle import read_cases
from group_merge_oracle import BASE, invoke

SYNTHETIC = [
    dict(id="order", config={"commitBodyTable":True},
         manifest={"dependencies":{"tool-b":"1.0.0","tool-a":"1.0.0"}},
         proposals={"tool-b":["1.0.0","1.0.0","1.0.1"],"tool-a":["1.0.0","1.0.0","1.0.1"]},rows=2),
    dict(id="optout",config={"commitBodyTable":True,"packageRules":[{"matchPackageNames":["tool-b"],"commitBodyTable":False}]},
         manifest={"dependencies":{"tool-b":"1.0.0","tool-a":"1.0.0"}},
         proposals={"tool-b":["1.0.0","1.0.0","1.0.1"],"tool-a":["1.0.0","1.0.0","1.0.1"]},rows=1),
    dict(id="alias",config={"commitBodyTable":False,"packageRules":[{"matchDepNames":["friendly"],"commitBodyTable":True}]},
         manifest={"dependencies":{"tool-b":"1.0.0","friendly":"npm:remote@^1.0.0"}},
         proposals={"tool-b":["1.0.0","1.0.0","1.0.1"],"friendly":["^1.0.0","1.0.0","1.0.1"]},rows=1),
    dict(id="dedup",config={"commitBodyTable":True},
         manifest={"dependencies":{"b":"npm:remote@~1.0.0","a":"npm:remote@^1.0.0"}},
         proposals={"a":["^1.0.0","1.0.0","1.0.1"],"b":["~1.0.0","1.0.0","1.0.1"]},rows=1),
    dict(id="installed",config={"commitBodyTable":False,"packageRules":[{"matchUpdateTypes":["minor"],"commitBodyTable":True}]},
         manifest={"dependencies":{"tool-a":"^1.0.0","tool-b":"^2.0.0"}},
         proposals={"tool-a":["^1.0.0","1.0.5","1.1.0"],"tool-b":["^2.0.0","2.0.3","2.0.4"]},rows=1),
]

PROBE = r"""
import {readFileSync} from 'node:fs';
import json5 from 'json5';
import {getConfig} from './lib/config/defaults.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {classifyRelease} from './lib/workers/repository/process/lookup/update-type.ts';
import npmVersioning from './lib/modules/versioning/npm/index.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';
const rows=[];
for(const item of JSON.parse(readFileSync(0,'utf8'))) {
  const original=json5.parse(item.raw);
  const {config:resolved}=await resolveConfigPresets(original);
  const config=mergeChildConfig({...getConfig(),errors:[],warnings:[],semanticCommits:'disabled'},resolved);
  const file=extractPackageJson(JSON.parse(item.manifest),'package.json');
  let matched=0;
  for(const dep of file.deps) {
    normalizeDepNames(dep);
    dep.updates=[];
    const proposal=item.proposals[dep.depName];
    if(!proposal || !Object.hasOwn(item.proposals,dep.depName)) continue;
    const [current,actual,target]=proposal;
    if(dep.currentValue!==current || dep.datasource!=='npm' || dep.skipReason) throw Error('unsupported declaration');
    const prefix=current.match(/^[~^]/)?.[0]||'';
    if(!npmVersioning.matches(actual,current)) throw Error('outside declaration');
    dep.currentVersion=actual;
    const kind=classifyRelease(npmVersioning,actual,target);
    if(!['patch','minor','major'].includes(kind)) throw Error('unexpected update');
    const [newMajor,newMinor]=target.split('.').map(Number);
    dep.updates.push({newValue:prefix+target,newVersion:target,newMajor,newMinor,updateType:kind});
    matched++;
  }
  if(matched!==Object.keys(item.proposals).length) throw Error('ambiguous selection');
  const outcome=await branchifyUpgrades(config,{npm:[{...file,packageFile:'package.json'}]});
  if(outcome.errors.length || outcome.warnings.length) throw Error('unexpected diagnostic');
  const ordinary=outcome.branches.filter(b=>b.groupName===item.group);
  const others=outcome.branches.filter(b=>b.groupName!==item.group);
  if(ordinary.length!==1 || others.length!==1 || others[0].upgrades.length!==1 ||
     !others[0].upgrades.every(u=>u.updateType==='lockFileMaintenance')) throw Error('unexpected branch');
  const [branch]=ordinary;
  const marker='\n\n| datasource |';
  const start=branch.commitMessage.indexOf(marker);
  const table=start<0?null:branch.commitMessage.slice(start+2);
  rows.push({original,group:branch.groupName,table,branch_options:branch.postUpdateOptions,members:branch.upgrades.map(u=>({
      dep_name:u.depName,package:u.packageName,current:u.currentValue,next:u.newValue,
      from:u.currentVersion,to:u.newVersion,display:u.commitBodyTable,options:u.postUpdateOptions
  }))});
}
console.log(JSON.stringify({rows}));
"""


def cases(public):
    public_profiles=[]
    for case in read_cases(public):
        proposals={name:[current,current.lstrip("^~"),target]
                   for name,(current,target) in case["proposals"].items()}
        public_profiles.append(dict(case,proposals=proposals,rows=2 if case["project"]==ESLINT else 0))
    synthetic=[]
    for item in SYNTHETIC:
        raw=json.dumps(dict(extends=["config:best-practices"],groupName="sample",groupSingleUpdates=True,**item["config"]))
        synthetic.append(dict(project=item["id"],group="sample",raw=raw,manifest=json.dumps(item["manifest"]),
                              proposals=item["proposals"],rows=item["rows"]))
    return [*public_profiles,*synthetic]


def capture(root, profiles):
    verify(root)
    proc=subprocess.run(["node","--permission","--allow-fs-read=.","--input-type=module","-e",PROBE],
                        cwd=root,input=json.dumps(profiles).encode(),capture_output=True,check=True,timeout=120,
                        env={"PATH":os.environ["PATH"],"RENOVATE_X_IGNORE_RE2":"true","LOG_LEVEL":"fatal"})
    return load(proc.stdout)["rows"]


def validate(case,row):
    equal(row["group"],case["group"])
    require(len(row["members"])==len(case["proposals"]))
    names=set()
    unique=set()
    visible=({
        ESLINT:set(case["proposals"]), "order":{"tool-a","tool-b"}, "optout":{"tool-a"},
        "alias":{"friendly"}, "dedup":{"a","b"}, "installed":{"tool-a"},
    }).get(case["project"],set())
    manifest=json.loads(case["manifest"])
    declarations={}
    for section in ("dependencies","devDependencies","optionalDependencies","peerDependencies"):
        for name,value in manifest.get(section,{}).items():
            if name in case["proposals"]:
                require(name not in declarations)
                declarations[name]=value
    require(set(declarations)==set(case["proposals"]))
    updates=[]
    observed=[]
    for member in row["members"]:
        name=member["dep_name"]
        require(name in case["proposals"] and name not in names)
        names.add(name)
        current,actual,target=case["proposals"][name]
        prefix=current[0] if current.startswith(("^","~")) else ""
        equal([member["current"],member["next"],member["from"],member["to"]],[current,prefix+target,actual,target])
        declared=declarations[name]
        registry=declared[4:].rsplit("@",1)[0] if declared.startswith("npm:") else name
        equal(member["package"],registry)
        equal(member["display"],name in visible)
        if member["display"]:
            unique.add((member["package"],actual,target))
        update=dict(dep=dict(file="package.json",manager="npm",datasource="npm",
                             name=member["package"],current=current),next=prefix+target)
        updates.append(update)
        observed.append(dict(update=update,current_version=actual,new_version=target))
    equal(len(unique),case["rows"])
    table=row["table"]
    if unique:
        require(isinstance(table,str) and table.endswith("\n") and len(table.splitlines())==len(unique)+2)
    else:
        equal(table,None)
    return dict(name=case["group"],updates=updates),observed


def digest(value):
    return hashlib.sha256(value.encode()).hexdigest()


def native_request(case,group,observed,config):
    return dict(schema=1,base=BASE,profile=dict(base=BASE,config=config,config_sha256=digest(config),
                                               manifest=case["manifest"],manifest_sha256=digest(case["manifest"])),
                group=group,observed=dict(base=BASE,group=group["name"],members=observed))


def compare_one(binary,case,row):
    group,observed=validate(case,row)
    migration=subprocess.run([binary,"migrate"],input=case["raw"].encode(),env={},capture_output=True,timeout=15,check=True)
    require(not migration.stderr)
    equal(load(migration.stdout),row["original"])
    expected=dict(schema=1,full_config_supported=False,expected_base=BASE,rows=case["rows"],table=row["table"])
    for config in (case["raw"],migration.stdout.decode()):
        for reverse in (False,True):
            ordered=dict(group,updates=group["updates"][::-1] if reverse else group["updates"])
            request=native_request(case,ordered,observed[::-1],config)
            equal(invoke(binary,"preview-best-practices-commit-table",request),expected)
    return len(observed)


def compare(root,binary,public):
    profiles=cases(public)
    rows=capture(root,profiles)
    members=sum(compare_one(binary,case,row) for case,row in zip(profiles,rows,strict=True))
    return dict(revision=REVISION,public_configs=2,synthetic_configs=len(SYNTHETIC),members=members,
                table_comparisons=4*len(profiles),different=0)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--binary",type=Path,required=True)
    parser.add_argument("--public",type=Path,required=True)
    args=parser.parse_args()
    try:
        print(json.dumps(compare(args.root,args.binary.resolve(strict=True),args.public),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):
        sys.exit("Public commit table comparison failed or unavailable")
