"""Pinned source branch rendering and first-member controls, no repo writes.

Synthetic template controls are separate from the actual-pinned public
manifest/config/lock major plans in best_practices_composite_oracle.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, require
from best_practices_oracle import ESLINT, ROOT
from public_corpus import read_files
from groups_oracle import verify

PROBE=r"""
import {readFileSync} from 'node:fs';
import json5 from 'json5';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {getConfig} from './lib/config/defaults.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {flattenUpdates} from './lib/workers/repository/updates/flatten.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';
const {raw}=JSON.parse(readFileSync(0,'utf8'));
const base={...getConfig(),semanticCommits:'disabled',errors:[],warnings:[]};
const rows=[];
function proposal(kind,target){const [newMajor,newMinor,newPatch]=target.split('.').map(Number);return {updateType:kind,newVersion:target,newValue:target,newMajor,newMinor,newPatch};}
async function sample(id,settings,entries){
  const config=mergeChildConfig(base,settings);
  const file=extractPackageJson({dependencies:Object.fromEntries(entries.map(([name])=>[name,'1.0.0']))},'package.json');
  for(const d of file.deps){
    normalizeDepNames(d);d.currentVersion='1.0.0';
    const [,proposals]=entries.find(([name])=>name===d.depName);
    d.updates=proposals;
  }
  const pkg={...file,packageFile:'package.json'};
  const flat=await flattenUpdates(config,{npm:[pkg]});
  const branchify=await branchifyUpgrades(config,{npm:[pkg]});
  if(branchify.errors.length||branchify.warnings.length)throw Error('unexpected branch diagnostic');
  const ordinary=['major','minor','patch'];
  rows.push({id,flattened:flat.filter(u=>ordinary.includes(u.updateType)).map(u=>({name:u.depName,branch:u.branchName,group:u.groupName??null,slug:u.groupSlug??null,kind:u.updateType})),
    branches:branchify.branches.filter(b=>b.upgrades.some(u=>ordinary.includes(u.updateType))).map(b=>{
      const marker='\n\n| datasource |';const offset=b.commitMessage.indexOf(marker);
      return {branch:b.branchName,group:b.groupName??null,slug:b.groupSlug??null,
        members:b.upgrades.map(u=>u.depName),kinds:b.upgrades.map(u=>u.updateType),auto:b.automerge,platform:b.platformAutomerge,
        automerge_type:b.automergeType,min_size:b.minimumGroupSize,dashboard:b.dependencyDashboardApproval,
        pr_approval:b.dependencyDashboardPrApproval,table:offset<0?null:b.commitMessage.slice(offset+2),options:b.postUpdateOptions??[]};})});
}
await sample('same_name_separate',{groupName:'Shared group',automerge:true,platformAutomerge:true,packageRules:[
  {matchPackageNames:['a-tool'],platformAutomerge:false,dependencyDashboardApproval:true},
  {matchPackageNames:['z-tool'],prCreation:'approval'}]},[
  ['z-tool',[proposal('minor','1.1.0'),proposal('major','2.0.0')]],
  ['a-tool',[proposal('minor','1.1.0'),proposal('major','2.0.0')]]]);
await sample('singleton_group',{groupName:'Single tool'},[['tool',[proposal('major','2.0.0')]]]);
await sample('types_pair',{},[['@types/foo',[proposal('major','2.0.0')]],['foo',[proposal('major','2.0.0')]]]);
await sample('sanitizer_collision',{},[['@scope/foo',[proposal('major','2.0.0')]],['scope-foo',[proposal('major','2.0.0')]]]);
await sample('different_labels_same_slug',{packageRules:[{matchPackageNames:['z-tool'],groupName:'Zulu',groupSlug:'same'},
  {matchPackageNames:['a-tool'],groupName:'Alpha',groupSlug:'same'}]},[['z-tool',[proposal('major','2.0.0')]],['a-tool',[proposal('major','2.0.0')]]]);
await sample('cross_bucket_slug_collision',{packageRules:[{matchPackageNames:['a-tool'],groupName:'tools'},
  {matchPackageNames:['z-tool'],groupName:'major-tools'}]},[['a-tool',[proposal('major','2.0.0')]],['z-tool',[proposal('minor','1.1.0')]]]);
await sample('minimum_group_size',{groupName:'Minimum group',minimumGroupSize:2},[['tool',[proposal('major','2.0.0')]]]);
if(raw){
 const {config}=await resolveConfigPresets(json5.parse(raw));
 await sample('pinned_named_major',config,[['oxlint',[proposal('major','2.0.0')]],['@oxlint/plugins',[proposal('major','2.0.0')]]]);
 await sample('pinned_sanitizer_collision',config,[['@scope/foo',[proposal('major','2.0.0')]],['scope-foo',[proposal('major','2.0.0')]]]);
 await sample('pinned_punctuation_name',config,[['tool.name',[proposal('major','2.0.0')]]]);
}
console.log(JSON.stringify({rows}));
"""


def capture(root,raw=None):
    verify(root)
    proc=subprocess.run(["node","--permission","--allow-fs-read=.","--input-type=module","-e",PROBE],cwd=root,
        env={"PATH":os.environ["PATH"],"TZ":"UTC","LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true"},input=json.dumps(dict(raw=raw)).encode(),capture_output=True,check=True,timeout=90)
    rows={row["id"]:row for row in load(proc.stdout)["rows"]}
    require(len(rows)==(10 if raw is not None else 7))
    same={b["branch"]:b for b in rows["same_name_separate"]["branches"]}
    require(set(same)=={"renovate/shared-group","renovate/major-shared-group"})
    for b in same.values():
        require(b["members"]==["a-tool","z-tool"] and b["group"]=="Shared group" and b["platform"] is False and b["auto"] is True)
        require(b["min_size"]==1 and b["dashboard"] is True and b["pr_approval"] is True)
    single=rows["singleton_group"]["branches"][0]
    require(single["branch"]=="renovate/major-single-tool" and single["group"] is None and single["slug"]=="major-single-tool")
    types=rows["types_pair"]["branches"][0]
    require(types["branch"]=="renovate/foo-2.x" and types["members"]==["foo","@types/foo"])
    collision=rows["sanitizer_collision"]["branches"][0]
    require(collision["branch"]=="renovate/scope-foo-2.x" and len(collision["members"])==2)
    labels=rows["different_labels_same_slug"]["branches"][0]
    require(labels["branch"]=="renovate/major-same" and labels["group"]=="Alpha" and labels["members"]==["a-tool","z-tool"])
    cross=rows["cross_bucket_slug_collision"]["branches"][0]
    require(cross["branch"]=="renovate/major-tools" and set(cross["kinds"])=={"major","minor"})
    minimum=rows["minimum_group_size"]["branches"][0]
    require(minimum["min_size"]==2 and minimum["group"] is None)
    if raw is not None:
        named=rows["pinned_named_major"]["branches"][0]
        require(named["branch"]=="renovate/major-oxlint-monorepo" and named["group"]=="oxlint monorepo" and named["members"]==["@oxlint/plugins","oxlint"])
        require(named["options"]==["yarnDedupeHighest"] and named["table"] and named["auto"] is False)
        require(rows["pinned_sanitizer_collision"]["branches"][0]["branch"]=="renovate/scope-foo-2.x")
        require(rows["pinned_punctuation_name"]["branches"][0]["branch"]=="renovate/tool.name-2.x")
    return dict(revision=REVISION,controls=len(rows),native_checked=False,source_rows=rows)


def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument("root",type=Path);parser.add_argument("--public",type=Path);args=parser.parse_args()
    try:
        raw=None if args.public is None else read_files(args.public/ESLINT,load((ROOT/"fixtures/public-corpus.json").read_bytes())[ESLINT]["files"])["renovate.json5"]
        result=capture(args.root,raw)
        print(json.dumps({k:v for k,v in result.items() if k!="source_rows"},sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit("fixed branch identity source controls failed")

if __name__=="__main__":main()
