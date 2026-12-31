"""Original Pi workflow's fixed SHA/tag and synthetic source candidate branches."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from best_practices_oracle import PI, ROOT, WORKFLOW, equal
from public_pi_digest import ACTIONS, AGE
from compare import REVISION, load, require
from groups_oracle import verify
from public_corpus import read_files

NOW=1798761600
SCENARIOS=("unchanged","digest_missing","digest_before","digest_at","digest_after","patch_and_major",
           "coexisting_pending_minor","coexisting_eligible_minor","mixed_action_age","all_nonmajor_pending_digest_ready","one_ready_group")
PROBE=r"""
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {mock} from 'node:test';
import {Settings} from 'luxon';
import json5 from 'json5';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig,mergeChildConfig,applyDatasourceDefaultConfig} from './lib/config/index.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {extractPackageFile} from './lib/modules/manager/github-actions/extract.ts';
import {extractPackageFile as extractRegex} from './lib/modules/manager/custom/regex/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {getDatasourceFor,getDefaultVersioning} from './lib/modules/datasource/common.ts';
import * as memCache from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {calculateMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {flattenUpdates} from './lib/workers/repository/updates/flatten.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';
const {raw,workflow,file,dir,actions,now,age,scenarios}=JSON.parse(readFileSync(0,'utf8'));
GlobalConfig.set({localDir:dir});Settings.defaultZone='utc';Settings.now=()=>now*1000;mock.timers.enable({apis:['Date'],now:now*1000});
const original=json5.parse(raw);
const {config:resolved}=await resolveConfigPresets(original);
const full=mergeChildConfig({...getConfig(),semanticCommits:'disabled',errors:[],warnings:[]},resolved);
const canonical=x=>Array.isArray(x)?x.map(canonical):x&&typeof x==='object'?Object.fromEntries(Object.keys(x).sort().map(k=>[k,canonical(x[k])])):x;
const rawRulesText=JSON.stringify(canonical(resolved.packageRules));
const catalogDigest=createHash('sha256').update(rawRulesText).digest('hex');
const opts=getManagerConfig(full,'github-actions');
const inventory=await extractPackageFile(workflow,file,opts);
const rows=inventory.deps.filter(d=>d.depType==='action'&&d.datasource==='github-tags');
if(rows.length!==Object.keys(actions).length)throw Error('workflow action inventory drift');
for(const dep of rows){
  normalizeDepNames(dep);
  if(!actions[dep.depName]||dep.packageName!==dep.depName||dep.currentValue!==actions[dep.depName][0]||dep.currentDigest!==actions[dep.depName][1]||dep.skipReason||dep.digestManagedExternally)throw Error('pinned action identity drift');
}
if(original.customManagers.length!==1||!resolved.customManagers.length)throw Error('original custom manager drift');
const custom=resolved.customManagers.at(-1);
if(custom.customType!==original.customManagers[0].customType||JSON.stringify(custom.matchStrings)!==JSON.stringify(original.customManagers[0].matchStrings))throw Error('raw custom manager identity changed');const empty=await extractRegex(workflow,file,custom);
if(empty?.deps.length)throw Error('original CI now has custom regex matches');
const extra=await extractRegex(workflow+'\n# renovate: datasource=npm depName=tool lookupName=tool-package versioning=npm\n  TOOL_VERSION: "1.2.3"\n',file,custom);
if(extra?.deps.length!==1)throw Error('synthetic custom regex extraction drift');
const [extraDep]=extra.deps;normalizeDepNames(extraDep);
const syntheticRegex={name:extraDep.depName,package_name:extraDep.packageName,datasource:extraDep.datasource,versioning:extraDep.versioning,current:extraDep.currentValue};
const tags=getDatasourceFor('github-tags');const realReleases=tags.getReleases;const realDigest=tags.getDigest;
let active=null,calls=0,digestCalls=0;
tags.getReleases=async function(config){if(!active||config.packageName!==active.name)throw Error('unexpected lookup identity');calls++;return structuredClone(active.response);};
tags.getDigest=async function(){digestCalls++;throw Error('digest claim must be supplied by synthetic release row');};
const sha=(scenario,name,tag)=>createHash('sha1').update('synthetic-claim:'+scenario+':'+name+':'+tag).digest('hex');
function release(label,digest,seconds){return {version:label,newDigest:digest,gitRef:label,...(seconds===null?{}:{releaseTimestamp:new Date((now-seconds)*1000).toISOString()})};}
function projectUpdate(u){return {name:u.depName??null,type:u.updateType,bucket:u.bucket??null,current_value:u.currentValue??null,current_digest:u.currentDigest??null,
  new_value:u.newValue??null,new_version:u.newVersion??null,new_digest:u.newDigest??null,pending:u.pendingChecks??false,pending_versions:u.pendingVersions??[],
  group:u.groupName??null,slug:u.groupSlug??null,branch:u.branchName??null};}
const reports=[];
try {
 for(const scenario of scenarios){
  const used=[],lookups=[];
  for(const [index,original] of rows.entries()){
   const dep=structuredClone(original);const [ma,mi,pa]=dep.currentValue.slice(1).split('.').map(Number);
   const patch=`v${ma}.${mi}.${pa+1}`,minor=`v${ma}.${mi+1}.0`,major=`v${ma+1}.0.0`;
   const digestMoved=!['unchanged','patch_and_major'].includes(scenario);
   const currentAge=scenario==='digest_missing'?null:scenario==='digest_before'?age-1:scenario==='digest_at'?age:scenario==='mixed_action_age'&&index===0?age-1:age+1;
   const currentHash=digestMoved?sha(scenario,dep.depName,dep.currentValue):dep.currentDigest;
   const released=[release(dep.currentValue,currentHash,currentAge)];
   if(['patch_and_major','coexisting_pending_minor','coexisting_eligible_minor','mixed_action_age','all_nonmajor_pending_digest_ready','one_ready_group'].includes(scenario)){
     released.push(release(patch,sha(scenario,dep.depName,patch),scenario==='mixed_action_age'&&index===1?null:scenario==='all_nonmajor_pending_digest_ready'||scenario==='one_ready_group'&&index!==0?age-1:age));
     if(scenario!=='patch_and_major')released.push(release(minor,sha(scenario,dep.depName,minor),scenario==='coexisting_pending_minor'||scenario==='mixed_action_age'&&index===1||scenario==='all_nonmajor_pending_digest_ready'||scenario==='one_ready_group'&&index!==0?age-1:age+1));
     released.push(release(major,sha(scenario,dep.depName,major),scenario==='coexisting_eligible_minor'?age-1:age));
   }
   const actual=applyDatasourceDefaultConfig(mergeChildConfig(opts,{...dep,manager:'github-actions',packageFile:file}));
   actual.versioning??=getDefaultVersioning(actual.datasource);
   const pre=await applyPackageRules(actual,'pre-lookup');
   const sourceUrl=tags.getSourceUrl(dep.packageName);
   const after=await applyPackageRules({...pre,sourceUrl},'source-url');
   memCache.init();active={name:dep.packageName,response:{sourceUrl,registryUrl:'https://github.com',releases:released}};const before=calls;
   const result=(await lookupUpdates(pre)).unwrapOrThrow();
   if(calls!==before+1||result.warnings.length||result.skipReason==='internal-error')throw Error('unexpected lookup issue '+dep.depName+':'+scenario);
   dep.updates=result.updates;
   const effective=[];
   for(const update of result.updates){
    const cfg=await resolveUpdateTypeConfig({...after,...result,...update},update.updateType);
    effective.push({type:update.updateType,age_seconds:calculateMinimumReleaseAgeMs(cfg)/1000,group:cfg.groupName??null,auto:cfg.automerge,platform:cfg.platformAutomerge,mode:cfg.automergeType});
   }
   used.push(dep);lookups.push({name:dep.depName,tag:dep.currentValue,current_digest:dep.currentDigest,source_url:sourceUrl,released,updates:result.updates.map(projectUpdate),effective});
  }
  const pkg={...inventory,packageFile:file,deps:used};const flat=await flattenUpdates(full,{'github-actions':[pkg]});
  const branches=await branchifyUpgrades(full,{'github-actions':[pkg]});
  if(branches.errors.length||branches.warnings.length)throw Error('source branch error');
  reports.push({scenario,lookups,flattened:flat.map(projectUpdate),branches:branches.branches.map(b=>({name:b.branchName,group:b.groupName??null,slug:b.groupSlug??null,
    auto:b.automerge,platform:b.platformAutomerge,mode:b.automergeType,minimum_group_size:b.minimumGroupSize,
    pending:b.pendingChecks??false,members:b.upgrades.map(projectUpdate)}))});
 }
}finally {tags.getReleases=realReleases;tags.getDigest=realDigest;}
console.log(JSON.stringify({catalog_count:resolved.packageRules.length,catalog_digest:catalogDigest,raw_rules_text:rawRulesText,
 original_actions:rows.map(d=>({name:d.depName,tag:d.currentValue,digest:d.currentDigest})),actual_custom_regex_matches:0,synthetic_regex:syntheticRegex,
 reports,mocked_release_calls:calls,unbound_digest_calls:digestCalls}));
"""


def capture(root,public):
    verify(root);inventory=load((ROOT/"fixtures/public-corpus.json").read_bytes())
    files=read_files(public/PI,{path:inventory[PI]["files"][path] for path in (WORKFLOW,"renovate.json5")})
    with TemporaryDirectory() as dirname:
        proc=subprocess.run(["node","--permission","--allow-fs-read=.",f"--allow-fs-read={dirname}","--input-type=module","-e",PROBE],cwd=root,
            env={"PATH":os.environ["PATH"],"TZ":"UTC","LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true"},
            input=json.dumps(dict(raw=files["renovate.json5"],workflow=files[WORKFLOW],file=WORKFLOW,dir=dirname,actions=ACTIONS,now=NOW,age=AGE,scenarios=SCENARIOS)).encode(),
            capture_output=True,check=True,timeout=180)
    result=load(proc.stdout);equal(result["catalog_count"],796);equal(result["catalog_digest"],"100a31d17da03eedd653785bb89e504c3b02375c1358403d0ff0415aa292e0f9")
    validate(result)
    result.update(revision=REVISION,source_only=True,native_checked=False,workflow_sha256=hashlib.sha256(files[WORKFLOW].encode()).hexdigest(),config_sha256=hashlib.sha256(files["renovate.json5"].encode()).hexdigest())
    return result


def validate(result):
    equal(result["catalog_count"],796);equal(hashlib.sha256(result["raw_rules_text"].encode()).hexdigest(),result["catalog_digest"])
    equal({r["name"]:[r["tag"],r["digest"]] for r in result["original_actions"]},{n:list(v) for n,v in ACTIONS.items()})
    equal(result["actual_custom_regex_matches"],0)
    equal(result["synthetic_regex"],dict(name="tool",package_name="tool-package",datasource="npm",versioning="npm",current="1.2.3"))
    equal(result["mocked_release_calls"],33);equal(result["unbound_digest_calls"],0)
    equal([s["scenario"] for s in result["reports"]],list(SCENARIOS))
    sorted_names=sorted(ACTIONS)
    expected_types={"unchanged":[],"digest_missing":["digest"],"digest_before":["digest"],"digest_at":["digest"],"digest_after":["digest"],
                    "patch_and_major":["patch","major"],"coexisting_pending_minor":["patch","major","digest"],
                    "coexisting_eligible_minor":["minor","major","digest"],"mixed_action_age":["minor","major","digest"],
                    "all_nonmajor_pending_digest_ready":["minor","major","digest"],"one_ready_group":["minor","major","digest"]}
    total_lookup=total_flat=total_branch=total_members=0
    for scenario in result["reports"]:
        sid=scenario["scenario"];types=expected_types[sid];rows={r["name"]:r for r in scenario["lookups"]};require(set(rows)==set(ACTIONS))
        all_updates={}
        for name,(tag,sha) in ACTIONS.items():
            row=rows[name];equal([row["tag"],row["current_digest"],row["source_url"]],[tag,sha,"https://github.com/"+name])
            released={r["version"]:r for r in row["released"]};require(tag in released)
            equal([u["type"] for u in row["updates"]],types)
            equal([p["type"] for p in row["effective"]],types)
            for u,effect in zip(row["updates"],row["effective"],strict=True):
                k=u["type"];new=u["new_value"];require(new in released and u["new_digest"]==released[new]["newDigest"] and u["new_digest"]!=sha)
                equal(effect,dict(type=k,age_seconds=AGE,group=None if k=="major" else "github-actions non-major updates",auto=True,platform=False,mode="pr"))
                expected_pending=(k=="digest" and sid in ("digest_missing","digest_before")) or (k=="major" and sid=="coexisting_eligible_minor") or (sid=="mixed_action_age" and ((name=="actions/checkout" and k=="digest") or (name=="pnpm/action-setup" and k=="minor"))) or (k=="minor" and (sid=="all_nonmajor_pending_digest_ready" or sid=="one_ready_group" and name!="actions/checkout"))
                equal(u["pending"],expected_pending)
                maj,minor,patch=map(int,tag[1:].split('.'))
                equal(u["pending_versions"],[f"v{maj}.{minor+1}.0"] if sid=="coexisting_pending_minor" and k=="patch" else [])
                if k=="digest":equal(new,tag)
                else:require(new!=tag)
                all_updates[(name,k)]=u
        total_lookup+=len(all_updates);total_flat+=len(scenario["flattened"]);total_branch+=len(scenario["branches"]);total_members+=sum(len(b["members"]) for b in scenario["branches"])
        flat={(u["name"],u["type"]):u for u in scenario["flattened"]};require(set(flat)==set(all_updates))
        for key,u in flat.items():equal([u["new_value"],u["new_digest"],u["pending"],u["pending_versions"]],[all_updates[key]["new_value"],all_updates[key]["new_digest"],all_updates[key]["pending"],all_updates[key]["pending_versions"]])
        branches={b["name"]:b for b in scenario["branches"]}
        if sid=="unchanged":require(not branches);continue
        group=branches.pop("renovate/github-actions-non-major-updates");equal([group["group"],group["slug"],group["minimum_group_size"]],[None if sid=="one_ready_group" else "github-actions non-major updates","github-actions-non-major-updates",1])
        expected_group_type=types[0]
        expected_names=["actions/checkout"] if sid=="one_ready_group" else [n for n in sorted_names if sid!="mixed_action_age" or n!="pnpm/action-setup"]
        equal([(u["name"],u["type"]) for u in group["members"]],[(n,expected_group_type) for n in expected_names])
        equal(group["pending"],sid in ("digest_missing","digest_before","all_nonmajor_pending_digest_ready"))
        expect_majors="major" in types
        equal(len(branches),3 if expect_majors else 0)
        for b in [group,*branches.values()]:
            equal([b["auto"],b["platform"],b["mode"],b["minimum_group_size"]],[True,False,"pr",1])
            for u in b["members"]:equal([u["new_value"],u["new_digest"],u["pending"]],[flat[(u["name"],u["type"])]["new_value"],flat[(u["name"],u["type"])]["new_digest"],flat[(u["name"],u["type"])]["pending"]])
        if expect_majors:
            for name,(tag,_) in ACTIONS.items():
                major=int(tag.split('.')[0][1:])+1;slug=name.replace('/','-');b=branches[f"renovate/{slug}-{major}.x"]
                equal([b["group"],b["slug"],b["pending"],[(u["name"],u["type"]) for u in b["members"]]],[None,None,sid=="coexisting_eligible_minor",[(name,"major")]])
        if sid=="mixed_action_age":require(flat[("pnpm/action-setup","minor")]["pending"] and not flat[("pnpm/action-setup","digest")]["pending"] and all(u["name"]!="pnpm/action-setup" for u in group["members"]))
        if sid in ("all_nonmajor_pending_digest_ready","one_ready_group"):
            require(all(not flat[(n,"digest")]["pending"] for n in ACTIONS) and all(u["type"]=="minor" for u in group["members"]))
    equal([total_lookup,total_flat,total_branch,total_members],[63,63,28,45])


def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument("root",type=Path);parser.add_argument("public",type=Path);parser.add_argument("--show-rows",action="store_true");args=parser.parse_args()
    try:
        report=capture(args.root,args.public)
        if not args.show_rows:
            rows=report.pop("reports");report.pop("raw_rules_text")
            report.update(scenarios=len(rows),source_lookup_candidates=sum(len(row["updates"]) for s in rows for row in s["lookups"]),
                          flattened_candidates=sum(len(s["flattened"]) for s in rows),source_branches=sum(len(s["branches"]) for s in rows),
                          source_branch_members=sum(len(b["members"]) for s in rows for b in s["branches"]),synthetic_release_catalog=True,
                          target_commit_availability_verified=False,artifact_complete=False,executable=False)
        print(json.dumps(report,sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit("fixed Pi action candidate scope source comparison failed")

if __name__=='__main__':main()
