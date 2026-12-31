"""Fixed full-profile maintenance proposal/branch/schedule only; no package manager execution."""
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

LOCKS = {"package-lock.json": "npmLock", "pnpm-lock.yaml": "pnpmLockFile", "yarn.lock": "yarnLock"}
INSTANTS = ["2023-12-31T14:59:59Z", "2023-12-31T15:00:00Z", "2023-12-31T18:59:59Z", "2023-12-31T19:00:00Z",
            "2023-12-31T23:59:59Z", "2024-01-01T00:00:00Z", "2024-01-01T03:59:59Z", "2024-01-01T04:00:00Z",
            "2024-01-05T01:00:00Z", "2024-01-08T01:00:00Z", "2024-02-01T01:00:00Z"]
PROBE = r"""
import { readFileSync } from 'node:fs';
import json5 from 'json5';
import { Settings } from 'luxon';
import { getConfig } from './lib/config/defaults.ts';
import { resolveConfigPresets } from './lib/config/presets/index.ts';
import { createHash } from 'node:crypto';
import { getManagerConfig, mergeChildConfig } from './lib/config/index.ts';
import { applyPackageRules } from './lib/util/package-rules/index.ts';
import matchers from './lib/util/package-rules/matchers.ts';
import { extractPackageJson } from './lib/modules/manager/npm/extract/common/package-file.ts';
import { normalizeDepNames } from './lib/workers/repository/extract/manager-files.ts';
import { flattenUpdates } from './lib/workers/repository/updates/flatten.ts';
import { branchifyUpgrades } from './lib/workers/repository/updates/branchify.ts';
import { isScheduledNow } from './lib/workers/repository/update/branch/schedule.ts';
import { calcLimit } from './lib/workers/global/limits.ts';
import { calculatePackageManagerMinimumReleaseAgeMs } from './lib/util/minimum-release-age.ts';
const {samples,instants}=JSON.parse(readFileSync(0,'utf8'));
const rows=[];
const canonical=x=>Array.isArray(x)?x.map(canonical):x&&typeof x==='object'?Object.fromEntries(Object.keys(x).sort().map(k=>[k,canonical(x[k])])):x;
async function traceRules(config){
  let active={...config};const rules=active.packageRules??[];delete active.packageRules;
  const matched=[];
  for(let i=0;i<rules.length;i++){
    const rule=rules[i];let matches=true;
    for(const matcher of matchers){const test=await matcher.matches(active,rule);if(test!==undefined&&test!==null&&!test){matches=false;break;}}
    if(matches){matched.push(i);active=await applyPackageRules({...active,packageRules:[rule]});delete active.packageRules;}
  }
  return {active:{...active,packageRules:rules},matched};
}
for(const {id,raw,manifest,locks} of samples){
  const {config:resolved}=await resolveConfigPresets(json5.parse(raw));
  const config=mergeChildConfig({...getConfig(),semanticCommits:'disabled',errors:[],warnings:[]},resolved);
  const file=extractPackageJson(manifest,'package.json');
  if(!file)throw Error('no package file');
  for(const dep of file.deps){normalizeDepNames(dep);dep.updates=[];}
  Object.assign(file.managerData,locks);
  const packageFiles={npm:[{...file,packageFile:'package.json'}]};
  const flat=await flattenUpdates(config,packageFiles);
  const result=await branchifyUpgrades(config,packageFiles);
  if(result.errors.length||result.warnings.length)throw Error('unexpected branch diagnostic');
  if(flat.some(u=>u.updateType!=='lockFileMaintenance')||result.branches.some(b=>b.upgrades.some(u=>u.updateType!=='lockFileMaintenance')))
    throw Error('ordinary dependency update in maintenance-only case');
  const manager=getManagerConfig(config,'npm');
  const sourceRuleText=JSON.stringify(canonical(resolved.packageRules??[]));
  const sourceRuleDigest=createHash('sha256').update(sourceRuleText).digest('hex');
  const absentSelectors=['matchDatasources','matchPackageNames','matchDepNames','matchDepTypes','matchSourceUrls','matchCurrentValue'];
  const noMatch={missing_identity:0,other_literal_manager:0,distinct_lockfile_update:0,unresolved:[]};
  for(const [i,rule] of (resolved.packageRules??[]).entries()){
    if(absentSelectors.some(key=>Object.hasOwn(rule,key))){noMatch.missing_identity++;continue;}
    if(Array.isArray(rule.matchManagers)&&rule.matchManagers.length&&rule.matchManagers.every(m=>typeof m==='string'&&/^[a-z0-9.-]+$/.test(m)&&m!=='npm')){
      noMatch.other_literal_manager++;continue;
    }
    if(JSON.stringify(rule.matchJsonata)===JSON.stringify(['isLockfileUpdate = true'])){noMatch.distinct_lockfile_update++;continue;}
    noMatch.unresolved.push(i);
  }
  const packageFile=mergeChildConfig(manager,packageFiles.npm[0]);
  packageFile.minimumReleaseAgeRepository=manager.minimumReleaseAge;packageFile.parentDir='';packageFile.packageFileDir='';
  let trace=null;
  if(flat.length){
    let stage=mergeChildConfig(packageFile,packageFile.lockFileMaintenance);
    stage.updateType='lockFileMaintenance';stage.isLockFileMaintenance=true;
    const first=await traceRules(stage);stage=mergeChildConfig(first.active,first.active.lockFileMaintenance);
    const second=await traceRules(stage);
    for(const key of ['automerge','platformAutomerge','automergeType','schedule','minimumReleaseAge','groupName','postUpdateOptions','dependencyDashboardApproval','prCreation','prConcurrentLimit','prHourlyLimit']){
      if(JSON.stringify(second.active[key]??null)!==JSON.stringify(flat[0][key]??null))throw Error('trace differs from actual flatten: '+key);
    }
    trace={catalog_count:resolved.packageRules?.length??0,catalog_sha256:sourceRuleDigest,first:first.matched,second:second.matched,known_no_match:noMatch};
  }
  const projection=u=>({branch:u.branchName,manager:u.manager??null,package_file:u.packageFile??null,dep_name:u.depName??null,
    datasource:u.datasource??null,new_value:u.newValue??null,new_version:u.newVersion??null,group:u.groupName??null,slug:u.groupSlug??null,
    maintenance:u.isLockFileMaintenance??null,enabled:u.enabled??null,automerge:u.automerge,platform:u.platformAutomerge,type:u.automergeType,
    schedule:u.schedule,timezone:u.timezone??'UTC',update_not_scheduled:u.updateNotScheduled,recreate_when:u.recreateWhen,
    min_age:u.minimumReleaseAge??null,min_age_package_manager:u.minimumReleaseAgePackageManager??null,
    min_age_package_manager_sync:u.minimumReleaseAgePackageManagerSync??null,
    options:u.postUpdateOptions??[],dashboard_approval:u.dependencyDashboardApproval??null,pr_approval:u.dependencyDashboardPrApproval??null,
    concurrent:u.prConcurrentLimit??null,hourly:u.prHourlyLimit??null,
    manager_data_locks:Object.fromEntries(Object.entries(u.managerData??{}).filter(([k])=>['npmLock','pnpmLockFile','yarnLock'].includes(k)))});
  rows.push({id,trace,catalog_text:id==='eslint-plugin-with-tsc-error'||id==='pi-speed-mode'?sourceRuleText:null,root_enabled:config.lockFileMaintenance.enabled,root_schedule:config.lockFileMaintenance.schedule,
    flat:flat.map(projection),branches:result.branches.map(b=>({branch:b.branchName,group:b.groupName??null,slug:b.groupSlug??null,
      upgrades:b.upgrades.length,enabled:b.enabled??null,schedule:b.schedule,timezone:b.timezone??'UTC',
      automerge:b.automerge,platform:b.platformAutomerge,type:b.automergeType,update_not_scheduled:b.updateNotScheduled,recreate_when:b.recreateWhen,
      min_age:b.minimumReleaseAge??null,min_age_package_manager:b.minimumReleaseAgePackageManager??null,min_age_package_manager_sync:b.minimumReleaseAgePackageManagerSync??null,
      options:b.postUpdateOptions??[],dashboard_approval:b.dependencyDashboardApproval,pr_approval:b.dependencyDashboardPrApproval,
      concurrent:calcLimit(b.upgrades,'prConcurrentLimit'),hourly:calcLimit(b.upgrades,'prHourlyLimit'),
      passed_manager_age_ms:calculatePackageManagerMinimumReleaseAgeMs({config:b,manager:'npm',packageFile:'package.json',upgrades:[]}),
      scheduled:instants.map(t=>{Settings.now=()=>Date.parse(t);return isScheduledNow(b,'schedule');})}))});
}
console.log(JSON.stringify({rows}));
"""


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def samples(public):
    corpus = load((ROOT / "fixtures/public-corpus.json").read_bytes())
    rows=[]
    for project in (ESLINT, PI):
        files=read_files(public/project,corpus[project]["files"])
        manifest=files["package.json"]
        raw=files["renovate.json5"]
        locks={field:key for key,field in LOCKS.items() if key in files}
        rows.append(dict(id=project,raw=raw,manifest=json.loads(manifest),locks=locks,
                         binding=dict(config_sha256=digest(raw),manifest_sha256=digest(manifest),locks={key:digest(files[key]) for key in LOCKS if key in files})))
    manifest={"name":"synthetic-review","version":"1.0.0","dependencies":{"demo":"1.2.3"}}
    for sid, config, lock_names in [
        ("disabled",{},["yarn.lock"]),
        ("weekly-no-lock",{"extends":[":maintainLockFilesWeekly"]},[]),
        ("weekly-npm",{"extends":[":maintainLockFilesWeekly"]},["package-lock.json"]),
        ("monthly",{"extends":[":maintainLockFilesMonthly"]},["pnpm-lock.yaml"]),
        ("explicit-unrestricted",{"extends":[":maintainLockFilesWeekly"],"lockFileMaintenance":{"schedule":[]}},["yarn.lock"]),
        ("explicit-disabled",{"extends":[":maintainLockFilesWeekly"],"lockFileMaintenance":{"enabled":False}},["yarn.lock"]),
        ("manager-rule",{"extends":[":maintainLockFilesWeekly"],"packageRules":[{"matchManagers":["npm"],"matchUpdateTypes":["lockFileMaintenance"],"automerge":True,"platformAutomerge":False,"dependencyDashboardApproval":True,"prCreation":"approval"}]},["yarn.lock"]),
        ("branch-group",{"extends":[":maintainLockFilesWeekly"],"lockFileMaintenance":{"groupName":"All locks"}},["yarn.lock"]),
        ("schedule-timezone",{"extends":[":maintainLockFilesWeekly"],"timezone":"Asia/Tokyo"},["yarn.lock"]),
        ("manager-age",{"extends":[":maintainLockFilesWeekly"],"minimumReleaseAge":"3 days","npm":{"minimumReleaseAgePackageManager":"2 days","minimumReleaseAgePackageManagerSync":True}},["pnpm-lock.yaml"]),
        ("manager-age-floor",{"extends":[":maintainLockFilesWeekly"],"minimumReleaseAge":"1 day","npm":{"minimumReleaseAgePackageManager":"3 days","minimumReleaseAgePackageManagerSync":True}},["pnpm-lock.yaml"]),
        ("manager-age-sync-off",{"extends":[":maintainLockFilesWeekly"],"minimumReleaseAge":"7 days","npm":{"minimumReleaseAgePackageManager":"3 days","minimumReleaseAgePackageManagerSync":False}},["pnpm-lock.yaml"]),
        ("manager-age-rule-ignored",{"extends":[":maintainLockFilesWeekly"],"minimumReleaseAge":"1 day","npm":{"minimumReleaseAgePackageManager":"3 days","minimumReleaseAgePackageManagerSync":True},"packageRules":[{"matchManagers":["npm"],"matchUpdateTypes":["lockFileMaintenance"],"minimumReleaseAgePackageManager":"9 days","minimumReleaseAgePackageManagerSync":False}]},["pnpm-lock.yaml"]),
    ]:
        rows.append(dict(id=sid,raw=json.dumps(config),manifest=manifest,locks={LOCKS[k]:k for k in lock_names}))
    return rows


def capture(root, public):
    verify(root)
    case_rows=samples(public)
    probe=subprocess.run(["node","--permission","--allow-fs-read=.","--input-type=module","-e",PROBE],cwd=root,
        env={"PATH":os.environ["PATH"],"TZ":"UTC","LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true"},
        input=json.dumps(dict(samples=case_rows,instants=INSTANTS)).encode(),capture_output=True,check=True,timeout=120)
    observed=load(probe.stdout)["rows"]
    require(len(observed)==len(case_rows))
    validate(observed)
    return dict(revision=REVISION,profiles=len(case_rows),instants=INSTANTS,native_checked=False,
                binding={row["id"]:row["binding"] for row in case_rows if "binding" in row},source_rows=observed)


def validate(observed):
    rows={r["id"]:r for r in observed}
    require(len(rows)==len(observed)==15)
    weekly=[False]*5+[True,True,False,False,True,False]
    monthly=[False]*5+[True,True,False,False,False,True]
    tokyo=[False,True,True,False]+[False]*7
    for name,r in rows.items():
        require(len(r["flat"])==len(r["branches"]) in (0,1))
        if name in ("disabled","explicit-disabled"):
            require(not r["root_enabled"] and not r["flat"] and not r["branches"])
            continue
        require(r["root_enabled"] and len(r["flat"])==len(r["branches"])==1)
        f,b=r["flat"][0],r["branches"][0]
        equal([f[k] for k in ("manager","package_file","maintenance","dep_name","datasource","new_value","new_version")],
              ["npm","package.json",True,None,None,None,None])
        equal(b["upgrades"],1);equal(b["branch"],f["branch"])
        equal(b["group"],None)
        equal(b["update_not_scheduled"],True);equal(b["recreate_when"],"always")
        equal(b["scheduled"],monthly if name=="monthly" else [True]*len(INSTANTS) if name=="explicit-unrestricted" else tokyo if name=="schedule-timezone" else weekly)
    for name,kind,auto,platform,opts,quota,age,rule_count,rules_hash,missing,other in (
            (ESLINT,"yarnLock",False,True,["yarnDedupeHighest"],[0,0],"7days",793,"f2fecc2b3601c8bd9bfd5e1f73036742fe2448d4644be8bf5a7abb797c65daa2",788,4),
            (PI,"pnpmLockFile",True,False,[],[10,2],"7 days",796,"100a31d17da03eedd653785bb89e504c3b02375c1358403d0ff0415aa292e0f9",789,6)):
        r=rows[name];f,b=r["flat"][0],r["branches"][0]
        equal(list(f["manager_data_locks"]),[kind]);equal(b["branch"],"renovate/lock-file-maintenance")
        equal([b["automerge"],b["platform"],b["type"],b["options"],b["concurrent"],b["hourly"]], [auto,platform,"pr",opts,*quota])
        equal([b["min_age"],b["min_age_package_manager"],b["min_age_package_manager_sync"],b["passed_manager_age_ms"]], [age,"3 days",False,None])
        equal([b["dashboard_approval"],b["pr_approval"]],[False,False])
        equal(digest(r["catalog_text"]),rules_hash)
        equal(r["trace"],dict(catalog_count=rule_count,catalog_sha256=rules_hash,first=[],second=[],
              known_no_match=dict(missing_identity=missing,other_literal_manager=other,distinct_lockfile_update=1,unresolved=[])))
    equal(rows["weekly-no-lock"]["flat"][0]["manager_data_locks"],{})
    b=rows["manager-rule"]["branches"][0]
    equal([b["automerge"],b["platform"],b["dashboard_approval"],b["pr_approval"]],[True,False,True,True])
    equal(rows["manager-rule"]["trace"]["first"],[0]);equal(rows["manager-rule"]["trace"]["second"],[0])
    f,b=rows["branch-group"]["flat"][0],rows["branch-group"]["branches"][0]
    equal([f["group"],b["group"],b["slug"],b["branch"]],["All locks",None,"lock-file-maintenance-all-locks","renovate/lock-file-maintenance-all-locks"])
    for name,minimum,manager_min,sync,passed in (("manager-age","3 days","2 days",True,259200000),
        ("manager-age-floor","1 day","3 days",True,259200000),("manager-age-sync-off","7 days","3 days",False,None),
        ("manager-age-rule-ignored","1 day","3 days",True,259200000)):
        b=rows[name]["branches"][0]
        equal([b["min_age"],b["min_age_package_manager"],b["min_age_package_manager_sync"],b["passed_manager_age_ms"]],[minimum,manager_min,sync,passed])


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path);parser.add_argument("public",type=Path)
    parser.add_argument("--show-rows",action="store_true")
    args=parser.parse_args()
    try:
        report=capture(args.root,args.public)
        if not args.show_rows:
            rows=report.pop("source_rows")
            report.update(proposals=sum(len(r["branches"]) for r in rows),schedule_checks=sum(len(b["scheduled"]) for r in rows for b in r["branches"]),
                          source_package_rule_applications={n:next(r["trace"] for r in rows if r["id"]==n) for n in (ESLINT,PI)})
        print(json.dumps(report,sort_keys=True))
    except (OSError,KeyError,TypeError,ValueError,subprocess.SubprocessError):sys.exit("fixed maintenance branch intent source check failed")

if __name__=='__main__':main()
