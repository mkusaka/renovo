"""Compare public and synthetic root lifecycle policy against fixed Renovate."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from best_practices_oracle import ESLINT, PI, ROOT, equal
from compare import REVISION, load, require
from groups_oracle import verify
from public_corpus import read_files

SYNTHETIC = [
    dict(id="default", config="{extends:['config:best-practices']}", expected=(True,False,10,2)),
    dict(id="hidden", config="{extends:['config:best-practices'],dependencyDashboard:{enabled:false},prConcurrentLimit:0,prHourlyLimit:0}",
         expected=(False,False,0,0)),
    dict(id="approval", config="{extends:['config:best-practices'],dependencyDashboardApproval:true}",
         expected=(True,True,10,2)),
    dict(id="explicit", config="{extends:['config:best-practices'],dependencyDashboard:true,dependencyDashboardApproval:false,prConcurrentLimit:1,prHourlyLimit:3}",
         expected=(True,False,1,3)),
]
TRUSTED = [
    (False,False,0,0), (True,False,0,0), (True,False,1,1), (True,True,1,1),
]
USAGE = [(0,None), (0,0), (0,1), (0,2), (1,0), (10,0)]
BASE = "a"*40
HEAD = "b"*40

PROBE = """
import {readFileSync} from 'node:fs';
import json5 from 'json5';
import {getConfig} from './lib/config/defaults.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';
import {readDashboardBody} from './lib/workers/repository/dependency-dashboard.ts';
import {calcLimit} from './lib/workers/global/limits.ts';
import platforms from './lib/modules/platform/api.ts';
import {setPlatformApi} from './lib/modules/platform/index.ts';
let dashboard=false;
platforms.set('local',{findIssue:async()=>{dashboard=true;return null}});
setPlatformApi('local');
const rows=[];
for(const item of JSON.parse(readFileSync(0,'utf8'))){
  const {config:resolved}=await resolveConfigPresets(json5.parse(item.config));
  const config=mergeChildConfig({...getConfig(),errors:[],warnings:[],semanticCommits:'disabled'},resolved);
  dashboard=false;
  await readDashboardBody(config);
  const deps=[{depName:'widget',packageName:'widget',datasource:'npm',depType:'dependencies',
    currentValue:'1.0.0',currentVersion:'1.0.0',
    updates:[{newValue:'1.0.1',newVersion:'1.0.1',newMajor:1,newMinor:0,updateType:'patch'}]}];
  const result=await branchifyUpgrades(config,{npm:[{packageFile:'package.json',deps}]});
  if(result.errors.length || result.warnings.length) throw Error('unexpected diagnostics');
  const ordinary=result.branches.filter(b=>b.upgrades.some(u=>u.updateType==='patch'));
  const others=result.branches.filter(b=>!b.upgrades.some(u=>u.updateType==='patch'));
  if(ordinary.length!==1 || ordinary[0].upgrades.length!==1 ||
     others.length!==1 || others[0].upgrades.length!==1 ||
     !others[0].upgrades.every(u=>u.updateType==='lockFileMaintenance')) throw Error('unexpected branch');
  const [branch]=ordinary;
  rows.push({dashboard,approval:branch.dependencyDashboardApproval,
    concurrent:calcLimit(branch.upgrades,'prConcurrentLimit'),
    hourly:calcLimit(branch.upgrades,'prHourlyLimit')});
}
console.log(JSON.stringify({rows}));
"""


def cases(public):
    inventory=load((ROOT/"fixtures/public-corpus.json").read_bytes())
    result=[]
    for project, expected in [(ESLINT,(True,False,0,0)), (PI,(True,False,10,2))]:
        policy="renovate.json5"
        raw=read_files(public/project,{policy:inventory[project]["files"][policy]})[policy]
        result.append(dict(id=project,config=raw,expected=expected))
    return [*result,*SYNTHETIC]


def capture(root, profiles):
    verify(root)
    process=subprocess.run(
        ["node","--permission","--allow-fs-read=.","--input-type=module","-e",PROBE],cwd=root,
        env={"PATH":os.environ["PATH"],"RENOVATE_X_IGNORE_RE2":"true","LOG_LEVEL":"fatal"},
        input=json.dumps(profiles).encode(),capture_output=True,check=True,timeout=120)
    return load(process.stdout)["rows"]


def validate(profile,row):
    equal([row["dashboard"],row["approval"],row["concurrent"],row["hourly"]],list(profile["expected"]))


def group(name):
    return dict(name=name,updates=[dict(dep=dict(file="package.json",manager="npm",datasource="npm",
                                                  name=name,current="1.0.0"),next="1.0.1")])


def build(profile,trusted,usage,approved=False):
    display,approval,concurrent,hourly=trusted
    opened,created=usage
    desired=group("sample")
    open_prs=[dict(number=i+1,group=group(f"old-{i}"),head=HEAD,bot_owned=True,manually_edited=False)
              for i in range(opened)]
    open_prs.append(dict(number=opened+1,group=group("foreign"),head=HEAD,bot_owned=False,manually_edited=False))
    state=dict(base=BASE,complete=True,desired=[desired],open=open_prs,
               policy=dict(dependencyDashboard=display,dependencyDashboardApproval=approval,
                           prConcurrentLimit=concurrent,prHourlyLimit=hourly),
               repository_lifecycle_policy=dict(base=BASE,config=profile["config"],
                                                config_sha256=hashlib.sha256(profile["config"].encode()).hexdigest()))
    if created is not None:
        state["created_last_hour"]=created
    if approved:
        state["approvals"]=[dict(base=BASE,group=desired)]
    return state


def expectation(row,trusted,usage,approved=False):
    display,approval,concurrent,hourly=trusted
    opened,created=usage
    dashboard=display and row["dashboard"]
    required=approval or row["approval"]
    if required and not dashboard:
        return None
    concurrent_limits=[v for v in (concurrent,row["concurrent"]) if v]
    hourly_limits=[v for v in (hourly,row["hourly"]) if v]
    available=(not concurrent_limits or opened<min(concurrent_limits)) and (
        not hourly_limits or created is not None and created<min(hourly_limits))
    action="request_approval" if required and not approved else ("create" if available else "hold_quota")
    return dict(action=action,dashboard=dashboard)


def compare_one(binary,profile,row,trusted,usage,approved=False):
    state=build(profile,trusted,usage,approved)
    output=subprocess.run([binary,"lifecycle"],input=json.dumps(state).encode(),env={},
                          capture_output=True,timeout=20)
    expected=expectation(row,trusted,usage,approved)
    if expected is None:
        require(output.returncode==1 and not output.stdout
                and output.stderr==b"renovo: invalid lifecycle state\n")
        return True
    require(output.returncode==0 and not output.stderr)
    report=load(output.stdout)
    equal(report["expected_base"],BASE)
    decisions={decision["group"]:decision for decision in report["decisions"]}
    equal(len(decisions),len(state["open"])+1)
    equal(decisions.pop("sample"),dict(group="sample",number=None,expected_head=None,action=expected["action"]))
    for old in state["open"]:
        name=old["group"]["name"]
        equal(decisions[name],dict(group=name,number=old["number"],expected_head=HEAD,
                                    action="close" if old["bot_owned"] else "hold_foreign"))
    if expected["dashboard"]:
        dep=state["desired"][0]["updates"][0]["dep"]
        versions=[[dep[key] for key in ("file","manager","datasource","name","current")]+["1.0.1"]]
        equal(report["dashboard_update"],[dict(name="sample",number=None,
                                               approval_required=expected["action"]=="request_approval",
                                               waiting_for_quota=expected["action"]=="hold_quota",
                                               versions=versions)])
    else:
        equal(report["dashboard_update"],None)
    return False


def compare(root,binary,public):
    profiles=cases(public)
    rows=capture(root,profiles)
    checks=conflicts=0
    for profile,row in zip(profiles,rows,strict=True):
        validate(profile,row)
        for trusted in TRUSTED:
            for usage in USAGE:
                for approved in (False,True):
                    conflicts+=compare_one(binary,profile,row,trusted,usage,approved)
                    checks+=1
    return dict(revision=REVISION,public_configs=2,synthetic_configs=len(SYNTHETIC),
                lifecycle_comparisons=checks,intentional_conflict_holds=conflicts,different=0)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--binary",type=Path,required=True)
    parser.add_argument("--public",type=Path,required=True)
    args=parser.parse_args()
    try:
        print(json.dumps(compare(args.root,args.binary.resolve(strict=True),args.public),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):
        sys.exit("Root lifecycle policy comparison failed or unavailable")
