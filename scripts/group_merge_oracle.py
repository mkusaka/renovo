"""Compare ordinary grouped merge intent against the pinned Renovate branch generator."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

from best_practices_oracle import equal
from compare import REVISION, load, require
from groups_oracle import verify

NAMES = ("tool-b", "tool-a")
MANIFEST = json.dumps({"dependencies": {name: "1.0.0" for name in NAMES}})
BASE = "a" * 40
HEAD = "b" * 40
PROBE = """
import {readFileSync} from 'node:fs';
import {getConfig} from './lib/config/defaults.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';
const profiles=JSON.parse(readFileSync(0,'utf8'));
const rows=[];
for(const profile of profiles) {
  const {config:resolved}=await resolveConfigPresets(profile.config);
  const config=mergeChildConfig({...getConfig(),errors:[],warnings:[],semanticCommits:'disabled'},resolved);
  const deps=profile.names.map(name=>({
    depName:name,packageName:name,datasource:'npm',depType:'dependencies',
    currentValue:'1.0.0',currentVersion:'1.0.0',updates:[{
      newValue:'1.0.1',newVersion:'1.0.1',newMajor:1,newMinor:0,updateType:'patch'
    }]
  }));
  const result=await branchifyUpgrades(config,{npm:[{packageFile:'package.json',deps}]});
  if(result.errors.length||result.warnings.length) throw Error('branch diagnostic');
  const groups=result.branches.filter(branch=>branch.groupName==='sample');
  const other=result.branches.filter(branch=>branch.groupName!=='sample');
  if(groups.length!==1 || other.length!==1 || other[0].upgrades.length!==1 || !other[0].upgrades.every(u=>u.updateType==='lockFileMaintenance'))
    throw Error('unexpected branch classification');
  const [branch]=groups;
  rows.push({
    automerge:branch.automerge,platform_automerge:branch.platformAutomerge,
    automerge_type:branch.automergeType,maintenance:other.length,
    members:branch.upgrades.map(u=>({
      name:u.depName,automerge:u.automerge,platform_automerge:u.platformAutomerge,
      automerge_type:u.automergeType
    }))
  });
}
console.log(JSON.stringify({rows}));
"""


def profiles():
    root = dict(extends=["config:best-practices"], groupName="sample",
                groupSingleUpdates=True, separateMajorMinor=False,
                automerge=True, platformAutomerge=False)
    return [
        dict(id="managed", names=NAMES, config=root, trusted=True),
        dict(id="native", names=NAMES, config=dict(root, platformAutomerge=True), trusted=True),
        dict(id="member_opt_out", names=NAMES, config=dict(root, packageRules=[
            dict(matchPackageNames=["tool-b"], automerge=False)]), trusted=True),
        dict(id="mixed_platform", names=NAMES, config=dict(root, packageRules=[
            dict(matchPackageNames=["tool-b"], platformAutomerge=True)]), trusted=True),
        dict(id="mixed_type", names=NAMES, config=dict(root, packageRules=[
            dict(matchPackageNames=["tool-b"], automergeType="branch")]), trusted=True),
        dict(id="trusted_disabled", names=NAMES, config=root, trusted=False),
        dict(id="reordered", names=tuple(reversed(NAMES)), config=root, trusted=True),
    ]


def expected(profile, branch):
    members = branch["members"]
    require(len(members) == len(NAMES))
    equal([m["name"] for m in members], sorted(NAMES))
    equal(branch["automerge"], all(m["automerge"] for m in members))
    equal(branch["platform_automerge"], members[0]["platform_automerge"])
    equal(branch["automerge_type"], members[0]["automerge_type"])
    equal(branch["maintenance"], 1)
    if not branch["automerge"]:
        status, mode = "member_opt_out", None
    elif (any(m["automerge_type"] != "pr" for m in members)
          or len({m["platform_automerge"] for m in members}) != 1):
        status, mode = "unsupported_mode", None
    else:
        mode = "platform_native_pr" if branch["platform_automerge"] else "renovo_managed_pr"
        status = "requested" if profile["trusted"] else "disabled_by_trusted_policy"
    return dict(status=status, mode=mode)


def invoke(binary, command, request):
    proc = subprocess.run([binary, command], input=json.dumps(request).encode(), env={},
                          capture_output=True, timeout=20, check=True)
    require(not proc.stderr)
    return load(proc.stdout)


def compare_one(binary, profile, branch):
    observation = expected(profile, branch)
    facts = {member["name"]: member for member in branch["members"]}
    candidates = [dict(dep_type="dependencies", dep_name=name, target="1.0.1",
                       publication_age_seconds=261000) for name in profile["names"]]
    request = dict(schema=1, config=json.dumps(profile["config"]), manifest=MANIFEST,
                   candidates=candidates)
    result = invoke(binary,"inspect-best-practices-candidates",request)
    require(result["full_config_supported"] is False)
    equal(len(result["decisions"]),len(candidates))
    member_policies = []
    updates = []
    for candidate, native in zip(candidates, result["decisions"], strict=True):
        name = candidate["dep_name"]
        flags = {key:native[key] for key in ("automerge","platform_automerge","automerge_type")}
        equal(flags, {key:facts[name][key] for key in flags})
        dep = dict(file="package.json",manager="npm",datasource="npm",name=name,current="1.0.0")
        updates.append(dict(dep=dep,next="1.0.1"))
        member_policies.append(dict(dep,next="1.0.1",**flags))
    group = dict(name="sample",updates=updates)
    state = dict(base=BASE,complete=True,desired=[group],
                 open=[dict(number=7,group=group,head=HEAD,bot_owned=True,manually_edited=False)],
                 policy=dict(automerge=profile["trusted"]),
                 checks=[dict(number=7,head=HEAD,base=BASE,behind=False,
                              required_checks_passed=True,reviews_satisfied=True,
                              mergeable=True,draft=False)],
                 group_merge_intents=[dict(base=BASE,group="sample",members=member_policies)])
    lifecycle = invoke(binary,"lifecycle",state)
    action = "automerge" if observation["status"] == "requested" else "unchanged"
    equal(lifecycle, dict(expected_base=BASE, dashboard_update=None, decisions=[
        dict(group="sample",number=7,expected_head=HEAD,action=action,merge_intent=observation)]))
    return observation["status"]


def compare(root, binary):
    verify(root)
    cases = profiles()
    proc = subprocess.run(
        ["node","--permission","--allow-fs-read=.","--input-type=module","-e",PROBE],
        cwd=root,input=json.dumps(cases).encode(),capture_output=True,check=True,timeout=120,
        env={"PATH":os.environ["PATH"],"RENOVATE_X_IGNORE_RE2":"true","LOG_LEVEL":"fatal"})
    rows=load(proc.stdout)['rows']
    statuses={}
    for profile,branch in zip(cases,rows,strict=True):
        statuses[profile["id"]]=compare_one(binary,profile,branch)
    equal(statuses, dict(managed="requested",native="requested",member_opt_out="member_opt_out",
                         mixed_platform="unsupported_mode",mixed_type="unsupported_mode",
                         trusted_disabled="disabled_by_trusted_policy",reordered="requested"))
    return dict(revision=REVISION,groups=len(cases),members=len(cases)*len(NAMES),
                intentional_mode_holds=2,trusted_policy_holds=1,different=0)


if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--binary",type=Path,required=True)
    args=parser.parse_args()
    try:
        print(json.dumps(compare(args.root,args.binary.resolve(strict=True)),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):
        sys.exit("Grouped merge intent comparison failed or unavailable")
