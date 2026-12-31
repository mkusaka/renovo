"""Composite finite patch selection on two fixed original public profiles.

Actual source manager extraction/lock current, full preset rules, candidate
age and grouping functions produce the reference. Future targets/times and
trusted policy are synthetic, not released availability or SCM operations.
"""
import argparse
import base64
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from best_practices_oracle import ESLINT, PI, ROOT, equal
from compare import REVISION, load, require
from groups_oracle import verify
from public_corpus import read_files
from group_merge_oracle import BASE

NOW = 1798761600
PROFILES = {
    ESLINT: {"lock": "yarn.lock", "runtime": "yarn_classic", "runtime_version": "1.22.22",
             "selected": ["compare-versions", "tslib"], "automerge": False, "platform": True,
             "group": "all non-major dependencies", "age": 3 * 86400 + 1800,
             "catalog_sha256":"f2fecc2b3601c8bd9bfd5e1f73036742fe2448d4644be8bf5a7abb797c65daa2"},
    PI: {"lock":"pnpm-lock.yaml", "runtime":"pnpm", "runtime_version":"12.26.0",
         "selected":["oxfmt","oxlint"], "automerge":True, "platform":False,
         "group":"npm non-major development dependencies", "age":7 * 86400 + 1800,
         "catalog_sha256":"100a31d17da03eedd653785bb89e504c3b02375c1358403d0ff0415aa292e0f9"},
}
SCENARIOS = ["at_boundary", "higher_eligible", "missing_higher", "all_pending", "one_pending"]
MIXED_SCENARIOS = ["mixed_patch_wins", "mixed_minor_wins", "mixed_split", "mixed_major_pending", "mixed_nonmajor_pending"]
SOURCES_SHA = "de1a578ebf268a2d1941b1701dd20c40969b04ae986e0ef56f7edc4c806a0231"

PROBE = r"""
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {Settings} from 'luxon';
import {mock} from 'node:test';
import json5 from 'json5';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig,mergeChildConfig,applyDatasourceDefaultConfig} from './lib/config/index.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {extractAllPackageFiles} from './lib/modules/manager/npm/extract/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {getDefaultVersioning} from './lib/modules/datasource/common.ts';
import {getDependency as npmGetDependency} from './lib/modules/datasource/npm/get.ts';
import {addMetaData} from './lib/modules/datasource/metadata.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import matchers from './lib/util/package-rules/matchers.ts';
import npmVersioning from './lib/modules/versioning/npm/index.ts';
import {resolveCurrentVersion} from './lib/workers/repository/process/lookup/current.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {filterVersions} from './lib/workers/repository/process/lookup/filter.ts';
import {groupReleasesIntoBuckets} from './lib/workers/repository/process/lookup/bucket.ts';
import {filterInternalChecks,resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {classifyRelease} from './lib/workers/repository/process/lookup/update-type.ts';
import {checkMinimumReleaseAge} from './lib/util/minimum-release-age.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';
import {flattenUpdates} from './lib/workers/repository/updates/flatten.ts';

const {dir,raw,sourceRecords,profile,scenarios,now,mixed}=JSON.parse(readFileSync(process.env.COMPOSITE_INPUT,'utf8'));
GlobalConfig.set({localDir:dir});
Settings.defaultZone='utc'; Settings.now=()=>now*1000;
mock.timers.enable({apis:['Date'],now:now*1000});
const {config:resolved}=await resolveConfigPresets(json5.parse(raw));
const full=mergeChildConfig({...getConfig(),errors:[],warnings:[],semanticCommits:'disabled'},resolved);
if(mixed){
  const branchKeys=['branchName','branchTopic','branchPrefix','additionalBranchPrefix','group','groupSingleUpdates','minimumGroupSize','sharedVariableName','hashedBranchLength','branchNameStrict','dependencyDashboardApproval','prCreation'];
  if(resolved.packageRules.some(rule=>branchKeys.some(key=>Object.hasOwn(rule,key))))throw Error('branch rules changed');
  if(full.branchPrefix!=='renovate/'||full.additionalBranchPrefix!==''||full.branchNameStrict!==false||full.hashedBranchLength||full.groupSingleUpdates!==false||
      full.group?.branchTopic!=='{{{groupSlug}}}'||full.branchName!=='{{{branchPrefix}}}{{{additionalBranchPrefix}}}{{{branchTopic}}}'||
      (full.minimumGroupSize??1)!==1||full.dependencyDashboardApproval||full.prCreation==='approval')throw Error('branch defaults drift');
}
const canonical=x=>Array.isArray(x)?x.map(canonical):x&&typeof x==='object'?
  Object.fromEntries(Object.keys(x).sort().map(k=>[k,canonical(x[k])])):x;
const rulesText=JSON.stringify(canonical(resolved.packageRules));
const rulesDigest=createHash('sha256').update(rulesText).digest('hex');
const sourceById=new Map();
for(const source of sourceRecords){
  if(source.status!=='observed')continue;
  const endpoint='https://example.invalid/';
  const response={getJson:async(url,opts,schema)=>{
    if(!url.startsWith(endpoint)||decodeURIComponent(url.slice(endpoint.length))!==source.name)throw Error('unexpected request');
    return {body:schema.parse({name:source.name,versions:{[source.version]:source.source_fields},'dist-tags':{latest:source.version}}),headers:{'cache-control':'public'}};
  }};
  const metadata=await npmGetDependency(response,endpoint,source.name);
  if(!metadata||metadata.releases.length!==1||metadata.releases[0].version!==source.version)throw Error('incorrect exact metadata');
  addMetaData(metadata,'npm',source.name);
  sourceById.set(source.name+'@'+source.version,{status:'observed',url:metadata.sourceUrl??null});
}
const [file]=await extractAllPackageFiles(getManagerConfig(full,'npm'),['package.json']);
const ordinary=file.deps.filter(d=>d.datasource==='npm'&&['dependencies','devDependencies'].includes(d.depType));
if(!ordinary.length)throw Error('missing ordinary declarations');
for(const dep of ordinary)normalizeDepNames(dep);
const originalRows=[];
for(const dep of ordinary){
  if(dep.skipReason||dep.depName!==dep.packageName)throw Error('unsupported actual direct declaration');
  const current=dep.lockedVersion??(npmVersioning.isVersion(dep.currentValue)?dep.currentValue:null);
  if(!current||!npmVersioning.matches(current,dep.currentValue))throw Error('actual current missing');
  const source=sourceById.get(dep.packageName+'@'+current)??{status:'unobserved'};
  const original=applyDatasourceDefaultConfig(mergeChildConfig(getManagerConfig(full,'npm'),{...dep,packageFile:'package.json'}));
  original.versioning??=getDefaultVersioning(original.datasource);
  const pre=await applyPackageRules(original,'pre-lookup');
  const metadata=await applyPackageRules({...pre,sourceUrl:source.url??undefined},'source-url');
  if(mixed && (metadata.separateMajorMinor!==true || metadata.separateMinorPatch!==false || metadata.separateMultipleMinor!==false || metadata.separateMultipleMajor!==false))throw Error('unexpected raw bucket defaults');
  const absentMetadata=await applyPackageRules({...pre,sourceUrl:undefined},'source-url');
  originalRows.push({dep,current,source,metadata,absentMetadata});
}
async function matchAll(config,rule){
  for(const matcher of matchers){
    const result=await matcher.matches(config,rule);
    if(result!==undefined&&result!==null&&!result)return false;
  }
  return true;
}
async function sourceMatches(config,sourceUnknown=false){
  let active={...config}; const applied=[],possibleSource=[];
  for(let i=0;i<resolved.packageRules.length;i++){
    const rule=resolved.packageRules[i];
    if(sourceUnknown&&Object.hasOwn(rule,'matchSourceUrls')){
      const partial={...rule};delete partial.matchSourceUrls;
      if(await matchAll(active,partial))possibleSource.push(i);
    }
    if(await matchAll(active,rule)){
      applied.push(i); active=await applyPackageRules({...active,packageRules:[rule]},'update-type');
    }
  }
  return {applied,possibleSource};
}
const scenariosOut=[];
for(const scenario of scenarios){
  const declarations=[],candidateRows=[],depUpdates=new Map();
  for(const {dep,current,source,metadata,absentMetadata} of originalRows){
    const releaseRows=[{version:current,published:now-1000000}];
    const selected=profile.selected.indexOf(dep.depName);
    if(selected>=0){
      if(metadata.versioning!=='npm'||source.status!=='observed')throw Error('candidate context unobserved');
      const [major,minor,patch]=current.split('.').map(Number);
      const target1=[major,minor,patch+1].join('.'),target2=mixed?[major,minor+1,0].join('.'):[major,minor,patch+2].join('.');
      if(mixed){
        const target3=[major+1,0,0].join('.');
        const age1=scenario==='mixed_nonmajor_pending'?profile.age-1:profile.age;
        const age2=scenario==='mixed_minor_wins'||scenario==='mixed_split'&&selected===0||scenario==='mixed_major_pending'?profile.age+1:profile.age-1;
        const age3=scenario==='mixed_major_pending'?profile.age-1:profile.age;
        releaseRows.push({version:target1,published:now-age1},{version:target2,published:now-age2},{version:target3,published:now-age3});
      } else {
        const age1=scenario==='all_pending'||scenario==='one_pending'&&selected===1?profile.age-1:profile.age;
        const age2=scenario==='higher_eligible'?profile.age+1:scenario==='missing_higher'||scenario==='all_pending'?null:profile.age-1;
        releaseRows.push({version:target1,published:now-age1},{version:target2,published:age2===null?null:now-age2});
      }
    }
    declarations.push({dep_type:dep.depType,dep_name:dep.depName,current_version:current,source,releases:releaseRows});
    if(selected<0)continue;
    const releases=releaseRows.map(r=>({version:r.version,...(r.published===null?{}:{releaseTimestamp:new Date(r.published*1000).toISOString()})}));
    const strategy=resolveRangeStrategy(metadata);
    const currentVersion=resolveCurrentVersion(dep.currentValue,dep.lockedVersion,npmVersioning,strategy,undefined,releases);
    if(currentVersion!==current)throw Error('fixture raw current differs from actual locked review');
    const cfg={...metadata,currentVersion};
    const filtered=filterVersions(cfg,current,releases.at(-1).version,releases,npmVersioning);
    const buckets=groupReleasesIntoBuckets(cfg,current,filtered,npmVersioning);
    const bucketKeys=Object.keys(buckets).sort();
    if(JSON.stringify(bucketKeys)!==JSON.stringify(mixed?['major','non-major']:['non-major']))throw Error('unexpected source bucket');
    const checksByTarget=new Map();
    for(const [bucket,versions] of Object.entries(buckets)){
      const checks=await filterInternalChecks(cfg,npmVersioning,bucket,[...versions].sort((a,b)=>npmVersioning.sortVersions(a.version,b.version)));
      for(const row of versions)checksByTarget.set(row.version,{checks,bucket});
    }
    for(const release of filtered){
      const kind=classifyRelease(npmVersioning,current,release.version);
      if(!mixed&&kind!=='patch')throw Error('not patch candidate');
      const {checks,bucket}=checksByTarget.get(release.version);
      const sourceCfg={...cfg,...release,newVersion:release.version};
      const policy=await resolveUpdateTypeConfig(sourceCfg,kind);
      const check=checkMinimumReleaseAge(policy,release.releaseTimestamp);
      if(check.minimumReleaseAgeMs!==profile.age*1000||policy.internalChecksFilter!=='strict')throw Error('wrong age policy');
      const next=npmVersioning.getNewValue({currentValue:dep.currentValue,currentVersion:current,newVersion:release.version,rangeStrategy:strategy==='pin'?'replace':strategy});
      const trace=await sourceMatches(mergeChildConfig({...sourceCfg,updateType:kind},sourceCfg[kind]));
      let absentTrace=null;
      if(scenario==='at_boundary'){
        const absentCfg={...absentMetadata,currentVersion:current,...release,newVersion:release.version};
        absentTrace=await sourceMatches(mergeChildConfig({...absentCfg,updateType:kind},absentCfg[kind]),true);
        if(absentTrace.possibleSource.some(i=>absentTrace.applied.includes(i)))throw Error('absent source matched source selector');
      }
      candidateRows.push({name:dep.depName,version:release.version,next,kind,bucket,group_name:policy.groupName??null,
          group_slug:policy.groupSlug??null,pending:check.isPending,age:profile.age,matched:trace.applied,
          absent_matched:absentTrace?.applied??null,unobserved_source_possible:absentTrace?.possibleSource??null,
          eligible_selected:!checks.pendingChecks&&checks.release?.version===release.version});
      if(!checks.pendingChecks&&checks.release?.version===release.version){
        const [newMajor,newMinor,newPatch]=release.version.split('.').map(Number);
        const chosen=depUpdates.get(dep.depName)??{currentVersion:current,sourceUrl:source.url??undefined,updates:[]};
        chosen.updates.push({newVersion:release.version,newValue:next,updateType:kind,newMajor,newMinor,newPatch,releaseTimestamp:release.releaseTimestamp});
        depUpdates.set(dep.depName,chosen);
      }
    }
  }
  const packageFile={...file,packageFile:'package.json',deps:file.deps.map(dep=>{
    const chosen=depUpdates.get(dep.depName);
    return chosen&&['dependencies','devDependencies'].includes(dep.depType)?{
      ...dep,currentVersion:chosen.currentVersion,sourceUrl:chosen.sourceUrl,updates:chosen.updates
    }:{...dep,updates:[]};
  })};
  const flattened=await flattenUpdates(full,{npm:[packageFile]});
  const branchNames=flattened.filter(u=>['patch','minor','major'].includes(u.updateType)).map(u=>({name:u.depName,kind:u.updateType,
    release:u.newVersion,branch_name:u.branchName,group_name:u.groupName??null,group_slug:u.groupSlug??null}));
  const grouped=await branchifyUpgrades(full,{npm:[packageFile]});
  if(grouped.errors.length||grouped.warnings.length)throw Error('source branch diagnostic');
  const branches=grouped.branches.filter(b=>b.upgrades.some(u=>['patch','minor'].includes(u.updateType)));
  const majorBranches=grouped.branches.filter(b=>b.upgrades.some(u=>u.updateType==='major'));
  const nonmajorSelected=candidateRows.filter(row=>row.kind!=='major'&&row.eligible_selected).length;
  if(branches.length!==Number(nonmajorSelected>0)||branches.some(b=>b.upgrades.some(u=>u.updateType==='major')))throw Error('unexpected source branch distribution');
  const branch=branches[0];
  function branchSummary(branch){
    const marker='\n\n| datasource |';
    const start=branch.commitMessage.indexOf(marker);
    return {group_name:branch.groupName??null,group_slug:branch.groupSlug??null,branch_name:branch.branchName,
      first_member:branch.upgrades[0].depName,automerge:branch.automerge,platform:branch.platformAutomerge,
      automerge_type:branch.automergeType,minimum_group_size:branch.minimumGroupSize,
      dependency_dashboard_approval:branch.dependencyDashboardApproval,
      dependency_dashboard_pr_approval:branch.dependencyDashboardPrApproval,
      table:start<0?null:branch.commitMessage.slice(start+2),
      options:branch.postUpdateOptions??[],members:branch.upgrades.map(u=>({name:u.depName,current:u.currentValue,
        current_version:u.currentVersion,target:u.newVersion,next:u.newValue,kind:u.updateType}))};
  }
  scenariosOut.push({scenario,declarations,candidates:candidateRows,branch:branch?branchSummary(branch):null,
    branch_names:branchNames,major_branches:majorBranches.map(branchSummary)});
}
console.log(JSON.stringify({rulesText,rulesDigest,scenarios:scenariosOut}));
"""


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def capture(root, public, sources, *, mixed=False):
    verify(root)
    records = sources.read_bytes()
    require(hashlib.sha256(records).hexdigest() == SOURCES_SHA)
    source_rows = load(records)["rows"]
    inventory = load((ROOT / "fixtures/public-corpus.json").read_bytes())
    results = []
    for project, profile in PROFILES.items():
        files = read_files(public / project, inventory[project]["files"])
        with TemporaryDirectory() as dirname:
            directory = Path(dirname)
            for key in ("package.json",profile["lock"]):
                (directory / key).write_text(files[key])
            input_path=directory/"probe.json"
            input_path.write_text(json.dumps(dict(dir=dirname,raw=files["renovate.json5"],sourceRecords=source_rows,
                profile=profile,scenarios=MIXED_SCENARIOS if mixed else SCENARIOS,now=NOW,mixed=mixed)))
            proc=subprocess.run(["node","--permission","--allow-fs-read=.",f"--allow-fs-read={directory}",
                                 "--input-type=module","-e",PROBE],cwd=root,
                env={"PATH":os.environ["PATH"],"HOME":dirname,"TZ":"UTC","LOG_LEVEL":"fatal",
                     "COMPOSITE_INPUT":str(input_path),"RENOVATE_X_IGNORE_RE2":"true"},
                capture_output=True,check=True,timeout=180)
        result=load(proc.stdout)
        require(result["rulesDigest"] == profile["catalog_sha256"] == digest(result["rulesText"]))
        require([r["scenario"] for r in result["scenarios"]] == (MIXED_SCENARIOS if mixed else SCENARIOS))
        if mixed:
            require([sum(r["eligible_selected"] and r["kind"]!="major" for r in case["candidates"]) for case in result["scenarios"]]==[2,2,2,2,0])
            require([sum(r["eligible_selected"] and r["kind"]=="major" for r in case["candidates"]) for case in result["scenarios"]]==[2,2,2,0,2])
            require([set(r["kind"] for r in case["candidates"] if r["eligible_selected"] and r["kind"]!="major") for case in result["scenarios"]] == [{"patch"},{"minor"},{"patch","minor"},{"minor"},set()])
        else:
            require([sum(r["eligible_selected"] for r in case["candidates"]) for case in result["scenarios"]]==[2,2,2,0,1])
            for row in result["scenarios"][0]["candidates"]:
                require(row["unobserved_source_possible"] and not set(row["unobserved_source_possible"]) & set(row["absent_matched"]))
        results.append((project,profile,files,result))
    return results


def request_for(profile,files,result,case,recommended,automerge=True):
    basis=dict(base=BASE, config_sha256=digest(files["renovate.json5"]),manifest_sha256=digest(files["package.json"]),
        lock_path=profile["lock"],lock_sha256=digest(files[profile["lock"]]),rules_sha256=result["rulesDigest"],
        recommended_groups_sha256=digest(recommended))
    return dict(schema=1,profile=dict(basis=dict(basis),config=files["renovate.json5"],manifest=files["package.json"],
                lock=files[profile["lock"]],rules=result["rulesText"],recommended_groups=recommended),
        observed=dict(basis=dict(basis),origin="synthetic_finite",now=NOW,declarations=case["declarations"]),
        trusted=dict(basis=dict(basis),automerge=automerge,runtime=profile["runtime"],runtime_version=profile["runtime_version"],
            allowed_options=["yarnDedupeHighest"],dashboard=True,approval_required=False,concurrent_limit=3,
            hourly_limit=1,open_prs=2,created_this_hour=0))


def invoke(binary,request,valid=True):
    proc=subprocess.run([binary,"inspect-best-practices-composite"],input=json.dumps(request).encode(),
        env={},capture_output=True,timeout=45,check=False)
    if not valid:
        require(proc.returncode!=0 and not proc.stdout)
        return None
    if proc.returncode != 0:
        raise ValueError("native composite inspection rejected a valid reviewed input")
    require(not proc.stderr)
    return load(proc.stdout)


def compare_case(profile,case,report,automerge=True,scope="ordinary_patch"):
    require(not any(report[k] for k in ("full_config_supported","full_repository_plan","registry_availability_verified","artifact_complete","executable")))
    equal(report["origin"],"synthetic_finite")
    equal(report["scope"],scope)
    require(report["finite_scope_complete"])
    equal(report["finite_ordinary_patch_scope_complete"],scope=="ordinary_patch")
    equal(report["finite_ordinary_non_major_scope_complete"],scope=="ordinary_non_major")
    reports = {d["key"]["dep_name"]:d for d in report["declarations"] if d["key"]["dep_type"] in ("dependencies","devDependencies")}
    expected_release_rows={(r["name"],r["version"]):r for r in case["candidates"] if r["kind"]!="major"}
    observed_rows={(name,c["key"]["target"]):c for name,d in reports.items() for c in d["candidates"] if c["kind"] not in (None,"major")}
    if scope=="ordinary_non_major":
        expected_major={(r["name"],r["version"]):r for r in case["candidates"] if r["kind"]=="major"}
        actual_major={(name,c["key"]["target"]):c for name,d in reports.items() for c in d["candidates"] if c["kind"]=="major"}
        require(set(actual_major)==set(expected_major))
        for key,candidate in actual_major.items():
            equal(candidate["status"],"outside_independent_major_scope")
            equal(candidate["review_bucket"],"major")
            equal(candidate["next_value"],None)
            equal(candidate["group_name"],None)
            matched=set(candidate["cover"]["matched_rules"])
            conditional={r["index"] for r in candidate["cover"]["conditional_rules"]}
            require(matched <= set(expected_major[key]["matched"]) <= matched|conditional)
    require(set(expected_release_rows)==set(observed_rows))
    for key,expected in expected_release_rows.items():
        actual=observed_rows[key]
        equal(actual["kind"],expected["kind"])
        equal(actual["review_bucket"],"patch-only" if scope=="ordinary_patch" else "non-major")
        equal(actual["group_name"],expected["group_name"])
        if expected["group_slug"] is not None:
            equal(actual["group_slug"],expected["group_slug"])
        equal(actual["next_value"],expected["next"])
        equal(actual["effective_age_seconds"],expected["age"])
        equal(actual["status"]=="age_pending",expected["pending"])
        selected_status="selected_in_finite_patch_scope" if scope=="ordinary_patch" else "selected_in_finite_non_major_scope"
        equal(actual["status"]==selected_status,expected["eligible_selected"])
        cover=actual["cover"]
        require(cover["candidate_complete"])
        actual_matched=set(cover["matched_rules"])
        conditional={rule["index"] for rule in cover["conditional_rules"]}
        source_matched=set(expected["matched"])
        require(actual_matched <= source_matched <= actual_matched | conditional)
    selected=[r for r in expected_release_rows.values() if r["eligible_selected"]]
    equal(len(report["groups"]),int(bool(selected)))
    if not selected:
        return 0
    group=report["groups"][0]
    require(not group["artifact_complete"] and not group["branch_identity_complete"] and not group["executable"])
    equal(group["group"]["name"],profile["group"])
    expected_members={r["name"]:(r["version"],r["next"]) for r in selected}
    equal({m["key"]["declaration"]["dep_name"]:(m["key"]["target"],m["update"]["next"]) for m in group["members"]},expected_members)
    equal(group["finite_membership_complete"],len(selected)>=2)
    if len(selected)==1:
        equal(group["merge_preview"],None)
    else:
        branch=case["branch"]
        equal(branch["group_name"],group["group"]["name"])
        equal(group["known_members_commit_table"]["table"],branch["table"])
        equal(group["known_members_post_update"]["branch_options"],branch["options"])
        merge=group["merge_preview"]
        equal(merge["status"],"member_opt_out" if not profile["automerge"] else "requested" if automerge else "disabled_by_trusted_policy")
        equal(merge["mode"],None if not profile["automerge"] else "platform_native_pr" if profile["platform"] else "renovo_managed_pr")
    require(not group["known_members_post_update"]["executable"])
    return len(selected)


def native(binary,root,profiles):
    recommended=(root/"lib/data/monorepo.json").read_text()
    count=0
    negatives=0
    for project,profile,files,result in profiles:
        for case in result["scenarios"]:
            request=request_for(profile,files,result,case,recommended)
            report=invoke(binary,request)
            count+=compare_case(profile,case,report)
            if case["scenario"]=="at_boundary":
                # Reordering equivalent observations must not change the
                # identity, and a trusted flag independently changes it.
                reversed_request=copy.deepcopy(request)
                reversed_request["observed"]["declarations"].reverse()
                for obs in reversed_request["observed"]["declarations"]:obs["releases"].reverse()
                equal(invoke(binary,reversed_request),report)
                denied=request_for(profile,files,result,case,recommended,automerge=False)
                denied_out=invoke(binary,denied)
                compare_case(profile,case,denied_out,automerge=False)
                require(denied_out["groups"][0]["identity_sha256"]!=report["groups"][0]["identity_sha256"])
                # Stale basis, altered rules, wrong installed version, duplicate
                # names or scope, foreign target rows and unobserved source.
                for mutation in ("basis","rules","group_catalog","current","duplicate","foreign","missing_timestamp_key","duplicate_release","runtime"):
                    broken=copy.deepcopy(request)
                    if mutation=="basis":broken["observed"]["basis"]["base"]="b"*40
                    elif mutation=="rules":broken["profile"]["rules"]+=" "
                    elif mutation=="group_catalog":
                        broken["profile"]["recommended_groups"]+=" "
                        for key in ("profile","observed","trusted"):broken[key]["basis"]["recommended_groups_sha256"]=digest(broken["profile"]["recommended_groups"])
                    elif mutation=="current":broken["observed"]["declarations"][0]["current_version"]="0.0.1"
                    elif mutation=="duplicate":broken["observed"]["declarations"].append(copy.deepcopy(broken["observed"]["declarations"][0]))
                    elif mutation=="foreign":broken["observed"]["declarations"][0]["dep_name"]="not-in-manifest"
                    elif mutation=="missing_timestamp_key":del broken["observed"]["declarations"][0]["releases"][0]["published"]
                    elif mutation=="runtime":broken["trusted"]["runtime"]="pnpm" if profile["runtime"]=="yarn_classic" else "yarn_classic"
                    else:broken["observed"]["declarations"][0]["releases"].append(copy.deepcopy(broken["observed"]["declarations"][0]["releases"][0]))
                    invoke(binary,broken,valid=False);negatives+=1
                unknown=copy.deepcopy(request)
                chosen=next(d for d in unknown["observed"]["declarations"] if d["dep_name"]==profile["selected"][0])
                chosen["source"]={"status":"unobserved"}
                unknown_out=invoke(binary,unknown)
                require(not unknown_out["finite_ordinary_patch_scope_complete"] and all(g["merge_preview"] is None for g in unknown_out["groups"]))
                unknown_row=next(d for d in unknown_out["declarations"] if d["key"]["dep_name"]==profile["selected"][0])
                absent_source_expected={r["version"]:r for r in case["candidates"] if r["name"]==profile["selected"][0]}
                for candidate in unknown_row["candidates"]:
                    if candidate["kind"] is not None:
                        conditional={r["index"] for r in candidate["cover"]["conditional_rules"]}
                        require(set(absent_source_expected[candidate["key"]["target"]]["unobserved_source_possible"]) <= conditional)
                missing=copy.deepcopy(request)
                missing["observed"]["declarations"]=[d for d in missing["observed"]["declarations"] if d["dep_name"]!=profile["selected"][0]]
                missing_out=invoke(binary,missing)
                require(not missing_out["finite_ordinary_patch_scope_complete"] and all(g["merge_preview"] is None for g in missing_out["groups"]))
                absent=copy.deepcopy(request)
                next(d for d in absent["observed"]["declarations"] if d["dep_name"]==profile["selected"][0])["source"]={"status":"observed","url":None}
                absent_out=invoke(binary,absent)
                absent_row=next(d for d in absent_out["declarations"] if d["key"]["dep_name"]==profile["selected"][0])
                require(all(c["key"]["source_status"]=="observed_absent" for c in absent_row["candidates"]))
                for candidate in absent_row["candidates"]:
                    if candidate["kind"] is not None:
                        expected=absent_source_expected[candidate["key"]["target"]]
                        conditional={r["index"] for r in candidate["cover"]["conditional_rules"]}
                        matched=set(candidate["cover"]["matched_rules"])
                        require(not set(expected["unobserved_source_possible"]) & (matched|conditional))
                        require(matched <= set(expected["absent_matched"]) <= matched|conditional)
                full_usage=copy.deepcopy(request);full_usage["trusted"]["open_prs"]=3
                equal(invoke(binary,full_usage)["root_policy"]["room_for_one"],False)
                unknown_usage=copy.deepcopy(request);unknown_usage["trusted"]["open_prs"]=None
                equal(invoke(binary,unknown_usage)["root_policy"]["room_for_one"],None)
                negatives+=5
    return dict(revision=REVISION,profiles=len(profiles),scenarios=len(profiles)*len(SCENARIOS),
        selected_patch_members=count,negative_controls=negatives,group_policy_differences=0,
        source_unobserved_possible_rule_union={project:len({idx for c in res["scenarios"][0]["candidates"] for idx in c["unobserved_source_possible"]}) for project,_,_,res in profiles},
        synthetic_finite_catalog=True,full_config_supported=False,executable=False)


def native_mixed(binary,root,profiles):
    recommended=(root/"lib/data/monorepo.json").read_text()
    count=0;negative=0;major_outside=0
    for project,profile,files,result in profiles:
        for case in result["scenarios"]:
            request=request_for(profile,files,result,case,recommended)
            request["scope"]="ordinary_non_major"
            report=invoke(binary,request)
            count+=compare_case(profile,case,report,scope="ordinary_non_major")
            major_outside+=sum(r["kind"]=="major" for r in case["candidates"])
            # Same observed catalog, old patch-only mode must continue to
            # hold nonpatch members; independent major never enters a
            # selected non-major group under the new explicit mode.
            if case["scenario"]=="mixed_patch_wins":
                old=copy.deepcopy(request);del old["scope"]
                old_out=invoke(binary,old)
                require(not old_out["finite_scope_complete"] and all(g["merge_preview"] is None for g in old_out["groups"]))
                require(any(c["status"]=="outside_patch_selection_scope" for d in old_out["declarations"] for c in d["candidates"]))
                # Removing independent major rows cannot alter the chosen
                # non-major membership, but the review hash binds all input.
                without_major=copy.deepcopy(request)
                for obs in without_major["observed"]["declarations"]:
                    base_major=int(obs["current_version"].split('.')[0])
                    obs["releases"]=[r for r in obs["releases"] if int(r["version"].split('.')[0])==base_major]
                no_major=invoke(binary,without_major)
                require(no_major["finite_scope_complete"])
                equal(no_major["groups"][0]["group"],report["groups"][0]["group"])
                require(no_major["groups"][0]["identity_sha256"]!=report["groups"][0]["identity_sha256"])
                # Even identical patch-valued groups under both modes get
                # distinct scope-specific review identities.
                only_patch=copy.deepcopy(without_major)
                for obs in only_patch["observed"]["declarations"]:
                    base_minor=int(obs["current_version"].split('.')[1])
                    obs["releases"]=[r for r in obs["releases"] if int(r["version"].split('.')[1])==base_minor]
                newer=invoke(binary,only_patch)
                patch=copy.deepcopy(only_patch);del patch["scope"]
                older=invoke(binary,patch)
                require(newer["finite_scope_complete"] and older["finite_scope_complete"])
                equal(newer["groups"][0]["group"],older["groups"][0]["group"])
                require(newer["groups"][0]["identity_sha256"]!=older["groups"][0]["identity_sha256"])
                unsupported=copy.deepcopy(request);unsupported["scope"]="ordinary_all"
                invoke(binary,unsupported,valid=False)
                unknown=copy.deepcopy(request)
                next(d for d in unknown["observed"]["declarations"] if d["dep_name"]==profile["selected"][0])["source"]={"status":"unobserved"}
                unknown_out=invoke(binary,unknown)
                require(not unknown_out["finite_scope_complete"] and all(g["merge_preview"] is None for g in unknown_out["groups"]))
                negative+=5
    return dict(revision=REVISION,scope="ordinary_non_major",profiles=len(profiles),scenarios=len(profiles)*len(MIXED_SCENARIOS),
        selected_nonmajor_members=count,independent_major_rows=major_outside,negative_controls=negative,
        group_policy_differences=0,synthetic_finite_catalog=True,full_config_supported=False,executable=False)

def selected_scope_candidate(row,scope):
    return row["kind"]=="major" if scope=="ordinary_major" else True


def compare_branch_scope(profile,case,report,scope):
    require(report["finite_scope_complete"] and report["scope"]==scope)
    require(not any(report[k] for k in ("full_config_supported","full_repository_plan","registry_availability_verified","artifact_complete","executable",
        "finite_ordinary_patch_scope_complete","finite_ordinary_non_major_scope_complete")))
    equal(report["finite_ordinary_major_scope_complete"],scope=="ordinary_major")
    equal(report["finite_separate_buckets_scope_complete"],scope=="ordinary_separate_buckets")
    expected_candidates={(r["name"],r["version"]):r for r in case["candidates"]}
    actual_candidates={(d["key"]["dep_name"],c["key"]["target"]):c for d in report["declarations"] for c in d["candidates"] if c["kind"] is not None}
    require(set(expected_candidates)==set(actual_candidates))
    rendered={(r["name"],r["release"],r["kind"]):r for r in case["branch_names"]}
    status="selected_in_finite_major_scope" if scope=="ordinary_major" else "selected_in_finite_separate_buckets_scope"
    for key,source in expected_candidates.items():
        actual=actual_candidates[key];equal(actual["kind"],source["kind"])
        equal(actual["review_bucket"],source["bucket"])
        cover=actual["cover"];matched=set(cover["matched_rules"]);conditional={r["index"] for r in cover["conditional_rules"]}
        require(matched<=set(source["matched"])<=matched|conditional)
        if not selected_scope_candidate(source,scope):
            equal(actual["status"],"outside_independent_non_major_scope")
            require(actual["next_value"] is None and actual["branch"] is None)
            continue
        require(cover["candidate_complete"])
        equal(actual["group_name"],source["group_name"])
        equal(actual["effective_age_seconds"],source["age"])
        equal(actual["next_value"],source["next"])
        equal(actual["status"]=="age_pending",source["pending"])
        equal(actual["status"]==status,source["eligible_selected"])
        if source["eligible_selected"]:
            expected=rendered[(source["name"],source["version"],source["kind"])]
            branch=actual["branch"]
            equal(branch["branch_name"],expected["branch_name"])
            equal(branch["candidate_group_name"],expected["group_name"])
            equal(branch["source_group_slug"],expected["group_slug"])
    expected_branches=list(case["major_branches"])
    if scope=="ordinary_separate_buckets" and case["branch"] is not None:expected_branches.append(case["branch"])
    by_branch={b["branch_name"]:b for b in expected_branches}
    actual_branches={g["branch_review"]["branch_name"]:g for g in report["groups"]}
    require(set(actual_branches)==set(by_branch))
    for source_name,source_branch in by_branch.items():
        group=actual_branches[source_name];branch=group["branch_review"]
        require(group["finite_membership_complete"] and branch["finite_branch_identity_complete"] and not group["branch_identity_complete"] and not group["executable"] and not group["artifact_complete"])
        equal(group["group"]["name"],source_name)
        first=source_branch["members"][0];first_rendered=rendered[(first["name"],first["target"],first["kind"])]
        equal(branch["candidate_group_name"],first_rendered["group_name"])
        equal(branch["presentation_group_name"],source_branch["group_name"])
        equal(branch["source_group_slug"],source_branch["group_slug"])
        equal(group["effective_group_slug"],source_branch["group_slug"])
        equal(branch["first_member"],source_branch["first_member"])
        equal(branch["minimum_group_size"],source_branch["minimum_group_size"])
        equal(branch["source_dashboard_approval"],source_branch["dependency_dashboard_approval"])
        equal(branch["source_dashboard_pr_approval"],source_branch["dependency_dashboard_pr_approval"])
        equal(branch["source_automerge_all_members"],source_branch["automerge"])
        equal(branch["source_first_member_platform_automerge"],source_branch["platform"])
        equal(branch["source_first_member_automerge_type"],source_branch["automerge_type"])
        expected_members=[(m["name"],m["current"],m["current_version"],m["target"],m["next"]) for m in source_branch["members"]]
        actual_members=[(m["key"]["declaration"]["dep_name"],m["update"]["dep"]["current"],m["key"]["locked_version"],m["key"]["target"],m["update"]["next"]) for m in group["members"]]
        equal(actual_members,expected_members)
        equal(group["known_members_commit_table"]["table"],source_branch["table"])
        equal(group["known_members_post_update"]["branch_options"],source_branch["options"])
        equal(group["merge_preview"]["status"],"requested" if source_branch["automerge"] else "member_opt_out")
        equal(group["merge_preview"]["mode"],None if not source_branch["automerge"] else "platform_native_pr" if source_branch["platform"] else "renovo_managed_pr")
        require(not group["known_members_post_update"]["executable"])
    return sum(len(g["members"]) for g in report["groups"]),len(report["groups"])


def synthetic_branch_request(profile,files,result,case,recommended,names):
    request=request_for(profile,files,result,case,recommended);request["scope"]="ordinary_major"
    manifest=json.dumps({"name":"synthetic-review","version":"1.0.0","dependencies":{name:"1.0.0" for name in names}})
    lock_header="# synthetic source branch fixture\n# yarn lockfile v1\n\n"
    integrity="sha512-"+base64.b64encode(bytes(range(64))).decode()
    blocks=[]
    for name in names:
        selector=f"{name}@1.0.0";selector=json.dumps(selector) if name.startswith('@') else selector
        url=f"https://registry.yarnpkg.com/{name}/-/{name.rsplit('/',1)[-1]}-1.0.0.tgz#"+"1"*40
        blocks.append(f'{selector}:\n  version "1.0.0"\n  resolved {json.dumps(url)}\n  integrity {integrity}\n\n')
    lock=lock_header+''.join(blocks)
    request["profile"]["manifest"]=manifest;request["profile"]["lock"]=lock
    for scope in ("profile","observed","trusted"):
        request[scope]["basis"]["manifest_sha256"]=digest(manifest)
        request[scope]["basis"]["lock_sha256"]=digest(lock)
    request["observed"]["declarations"]=[dict(dep_type="dependencies",dep_name=name,current_version="1.0.0",
        source=dict(status="observed",url=None),releases=[dict(version="1.0.0",published=NOW-1000000),dict(version="2.0.0",published=NOW-1000000)]) for name in names]
    return request


def native_branch_modes(binary,root,profiles,controls):
    recommended=(root/"lib/data/monorepo.json").read_text()
    counts={"ordinary_major":[0,0],"ordinary_separate_buckets":[0,0]};negative=0
    for project,profile,files,result in profiles:
        for case in result["scenarios"]:
            outputs={}
            for scope in counts:
                request=request_for(profile,files,result,case,recommended);request["scope"]=scope
                report=invoke(binary,request);outputs[scope]=report
                members,branches=compare_branch_scope(profile,case,report,scope);counts[scope][0]+=members;counts[scope][1]+=branches
            if case["scenario"]=="mixed_patch_wins":
                combined={g["branch_review"]["branch_name"]:g for g in outputs["ordinary_separate_buckets"]["groups"]}
                for major in outputs["ordinary_major"]["groups"]:
                    branch=major["branch_review"]["branch_name"]
                    equal(major["group"],combined[branch]["group"])
                    require(major["identity_sha256"]!=combined[branch]["identity_sha256"])
                request=request_for(profile,files,result,case,recommended);request["scope"]="ordinary_separate_buckets"
                missing=copy.deepcopy(request)
                missing["observed"]["declarations"]=[obs for obs in missing["observed"]["declarations"] if obs["dep_name"]!=profile["selected"][0]]
                missing_out=invoke(binary,missing)
                require(not missing_out["finite_scope_complete"] and all(not g["finite_membership_complete"] and g["merge_preview"] is None and g["known_members_commit_table"] is None for g in missing_out["groups"]))
                unknown=copy.deepcopy(request)
                next(obs for obs in unknown["observed"]["declarations"] if obs["dep_name"]==profile["selected"][0])["source"]={"status":"unobserved"}
                unknown_out=invoke(binary,unknown)
                require(not unknown_out["finite_scope_complete"] and all(g["merge_preview"] is None for g in unknown_out["groups"]))
                negative+=2
    _,profile,files,result=next(p for p in profiles if p[0]==ESLINT)
    case=result["scenarios"][0];source=controls["source_rows"]
    named=invoke(binary,synthetic_branch_request(profile,files,result,case,recommended,["oxlint","@oxlint/plugins"]))
    require(named["finite_scope_complete"] and len(named["groups"])==1)
    expected=source["pinned_named_major"]["branches"][0];g=named["groups"][0];b=g["branch_review"]
    equal(b["branch_name"],expected["branch"]);equal(b["presentation_group_name"],expected["group"])
    equal([m["key"]["declaration"]["dep_name"] for m in g["members"]],expected["members"])
    equal(b["first_member"],expected["members"][0]);equal(g["known_members_commit_table"]["table"],expected["table"])
    equal(g["known_members_post_update"]["branch_options"],expected["options"])
    collided=invoke(binary,synthetic_branch_request(profile,files,result,case,recommended,["@scope/foo","scope-foo"]))
    require(not collided["finite_scope_complete"] and len(collided["groups"])==1)
    g=collided["groups"][0];b=g["branch_review"]
    equal(b["branch_name"],source["pinned_sanitizer_collision"]["branches"][0]["branch"])
    equal(b["identity_hold"],"ungrouped_sanitizer_collision")
    require(b["first_member"] is None and g["merge_preview"] is None and g["known_members_commit_table"] is None and g["known_members_post_update"] is None)
    punctuation=invoke(binary,synthetic_branch_request(profile,files,result,case,recommended,["tool.name"]))
    require(not punctuation["finite_scope_complete"] and not punctuation["groups"] and any(c["status"]=="held_branch_identity" for d in punctuation["declarations"] for c in d["candidates"]))
    return dict(revision=REVISION,profiles=len(profiles),major_scenarios=len(profiles)*len(MIXED_SCENARIOS),
        major_members=counts["ordinary_major"][0],major_branches=counts["ordinary_major"][1],separate_members=counts["ordinary_separate_buckets"][0],
        separate_branches=counts["ordinary_separate_buckets"][1],source_template_controls=controls["controls"],native_named_control_members=2,
        negative_controls=negative+2,source_native_differences=0,intentional_collision_or_punctuation_holds=2,full_config_supported=False,executable=False)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("public",type=Path)
    parser.add_argument("--sources",type=Path,default=ROOT/"fixtures/best-practices-audit/public-npm-current-sources.reference.json")
    parser.add_argument("--binary",type=Path)
    parser.add_argument("--mixed-source-only",action="store_true")
    parser.add_argument("--non-major",action="store_true")
    parser.add_argument("--all-scopes",action="store_true")
    parser.add_argument("--branch-scopes",action="store_true")
    args=parser.parse_args()
    try:
        require(not (args.binary and args.mixed_source_only))
        require(sum([args.mixed_source_only,args.non_major,args.all_scopes,args.branch_scopes])<=1)
        require(not args.branch_scopes or args.binary)
        require(not args.all_scopes or args.binary)
        profiles=capture(args.root,args.public,args.sources,mixed=args.mixed_source_only or args.non_major or args.branch_scopes)
        if args.mixed_source_only:
            print(json.dumps(dict(revision=REVISION,profiles=len(profiles),scenarios=len(profiles)*len(MIXED_SCENARIOS),
                nonmajor_selected=sum(sum(c["eligible_selected"] and c["kind"]!="major" for c in row["candidates"]) for _,_,_,r in profiles for row in r["scenarios"]),
                separate_major_selected=sum(sum(c["eligible_selected"] and c["kind"]=="major" for c in row["candidates"]) for _,_,_,r in profiles for row in r["scenarios"]),
                native_checked=False,synthetic_finite_catalog=True)))
        elif args.binary:
            binary=args.binary.resolve(strict=True)
            if args.all_scopes:
                mixed=capture(args.root,args.public,args.sources,mixed=True)
                from branch_identity_scope_oracle import capture as branch_controls
                raw=next(files["renovate.json5"] for project,_,files,_ in mixed if project==ESLINT)
                controls=branch_controls(args.root,raw)
                print(json.dumps(dict(patch=native(binary,args.root,profiles),non_major=native_mixed(binary,args.root,mixed),
                    branch_scopes=native_branch_modes(binary,args.root,mixed,controls)),sort_keys=True))
            elif args.branch_scopes:
                from branch_identity_scope_oracle import capture as branch_controls
                raw=next(files["renovate.json5"] for project,_,files,_ in profiles if project==ESLINT)
                print(json.dumps(native_branch_modes(binary,args.root,profiles,branch_controls(args.root,raw)),sort_keys=True))
            elif args.non_major:
                print(json.dumps(native_mixed(binary,args.root,profiles),sort_keys=True))
            else:
                print(json.dumps(native(binary,args.root,profiles),sort_keys=True))
        else:
            print(json.dumps(dict(revision=REVISION,profiles=len(profiles),scenarios=len(profiles)*len(SCENARIOS),
                selected=sum(sum(c["eligible_selected"] for c in row["candidates"]) for _,_,_,r in profiles for row in r["scenarios"]),
                source_unobserved_possible_rule_union={project:len({idx for c in res["scenarios"][0]["candidates"] for idx in c["unobserved_source_possible"]}) for project,_,_,res in profiles},
                native_checked=False)))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):
        sys.exit("fixed composite candidate comparison failed")

if __name__=="__main__":
    main()
