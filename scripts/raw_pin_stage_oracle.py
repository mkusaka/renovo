"""Source-only actual raw pin/replace stage evidence for original public npm profiles.

Synthetic finite releases intercept the actual pinned NpmDatasource method in
one Node process. No HTTP, credentials, artifact or provider action occurs.
"""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from best_practices_oracle import ESLINT, PI, ROOT
from compare import REVISION, load, require
from groups_oracle import verify
from public_corpus import read_files
from best_practices_composite_oracle import SOURCES_SHA, PROFILES as COMPOSITE_PROFILES, digest
from group_merge_oracle import BASE

PROFILES = {
    ESLINT: ("yarn.lock", ("eslint", "@types/estree")),
    PI: ("pnpm-lock.yaml", ("typescript", "@types/node", "@earendil-works/pi-coding-agent")),
}
NOW = 1798761600
SCENARIOS = ("lock_and_targets", "floor_and_targets", "sole_current_range", "sole_future_range", "missing_range", "pending_highest")

PROBE = r"""
import {readFileSync} from 'node:fs';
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
import {applyDatasourceFilters} from './lib/modules/datasource/index.ts';
import {NpmDatasource} from './lib/modules/datasource/npm/index.ts';
import {getDependency as npmGetDependency} from './lib/modules/datasource/npm/get.ts';
import {addMetaData} from './lib/modules/datasource/metadata.ts';
import * as memCache from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import * as versioning from './lib/modules/versioning/index.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveCurrentVersion} from './lib/workers/repository/process/lookup/current.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {filterVersions} from './lib/workers/repository/process/lookup/filter.ts';
import {groupReleasesIntoBuckets} from './lib/workers/repository/process/lookup/bucket.ts';
import {filterInternalChecks,resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {classifyRelease} from './lib/workers/repository/process/lookup/update-type.ts';
import {generateUpdate} from './lib/workers/repository/process/lookup/generate.ts';
import {stripNoopUpdates} from './lib/workers/repository/process/lookup/utils.ts';
import {checkMinimumReleaseAge} from './lib/util/minimum-release-age.ts';

const {dir,raw,sourceRows,names,scenarios,now}=JSON.parse(readFileSync(process.env.RAW_STAGE_INPUT,'utf8'));
GlobalConfig.set({localDir:dir});
Settings.defaultZone='utc';Settings.now=()=>now*1000;
mock.timers.enable({apis:['Date'],now:now*1000});
const {config:resolved}=await resolveConfigPresets(json5.parse(raw));
const canonical=x=>Array.isArray(x)?x.map(canonical):x&&typeof x==='object'?
  Object.fromEntries(Object.keys(x).sort().map(k=>[k,canonical(x[k])])):x;
const rulesText=JSON.stringify(canonical(resolved.packageRules));
const full=mergeChildConfig(getConfig(),resolved);
const [file]=await extractAllPackageFiles(getManagerConfig(full,'npm'),['package.json']);
const observed=file.deps.filter(dep=>names.includes(dep.depName)&&dep.depType==='devDependencies');
if(observed.length!==names.length)throw Error('wrong actual declaration set');
for(const dep of observed)normalizeDepNames(dep);
const sources=new Map();
for(const row of sourceRows){
  if(row.status!=='observed')continue;
  const endpoint='https://example.invalid/';
  const result=await npmGetDependency({getJson:async(url,opts,schema)=>{
    if(!url.startsWith(endpoint)||decodeURIComponent(url.slice(endpoint.length))!==row.name)throw Error('unexpected metadata call');
    return {body:schema.parse({name:row.name,versions:{[row.version]:row.source_fields},'dist-tags':{latest:row.version}}),headers:{'cache-control':'public'}};
  }},endpoint,row.name);
  addMetaData(result,'npm',row.name);
  sources.set(row.name+'@'+row.version,result.sourceUrl??null);
}
let active=null,intercepted=0;
const realGet=NpmDatasource.prototype.getReleases;
NpmDatasource.prototype.getReleases=async function(config){
  if(!active||config.packageName!==active.name)throw Error('unexpected datasource request');
  intercepted++;
  return structuredClone(active.response);
};
const projectRows=[];
try{
 for(const dep of observed){
  if(!dep.currentValue.startsWith('^')||!dep.lockedVersion||dep.skipReason||dep.depName!==dep.packageName)throw Error('unsupported actual declaration');
  const actual=applyDatasourceDefaultConfig(mergeChildConfig(getManagerConfig(full,'npm'),{...dep,packageFile:'package.json'}));
  actual.versioning??=getDefaultVersioning(actual.datasource);
  const pre=await applyPackageRules(actual,'pre-lookup');
  const sourceUrl=sources.get(dep.packageName+'@'+dep.lockedVersion);
  if(!sourceUrl)throw Error('missing exact current metadata');
  const cfg=await applyPackageRules({...pre,sourceUrl},'source-url');
  const api=versioning.get(cfg.versioning);
  const strategy=resolveRangeStrategy(cfg);
  if(strategy!=='pin')throw Error('raw dev pin rule not applied');
  const floor=dep.currentValue.slice(1),locked=dep.lockedVersion;
  if(!api.matches(locked,dep.currentValue)||!api.isVersion(floor))throw Error('current lock not in range');
  const [ma,mi,pa]=locked.split('.').map(Number);
  const patch=[ma,mi,pa+1].join('.'),minor=[ma,mi+1,0].join('.'),major=[ma+1,0,0].join('.');
  // Caret ^0.0.x admits no advancing patch, so a synthetic future in-range
  // release cannot be constructed for that declaration. Record this as a
  // control rather than mislabeled raw-current drift.
  const future=api.matches(patch,dep.currentValue)?patch:api.matches(minor,dep.currentValue)?minor:null;
  const rows=[];
  for(const scenario of scenarios){
    let labels;
    switch(scenario){
      case 'lock_and_targets':labels=[locked,patch,minor,major];break;
      case 'floor_and_targets':labels=[floor,locked,patch,minor,major];break;
      case 'sole_current_range':labels=[floor,major];break;
      case 'sole_future_range':if(!future)continue;labels=[future,major];break;
      case 'missing_range':labels=[major];break;
      case 'pending_highest':labels=[locked,patch,minor,major];break;
    }
    labels=[...new Set(labels)].sort((a,b)=>api.sortVersions(a,b));
    const response={releases:labels.map(version=>({version,
        releaseTimestamp:new Date((now-(scenario==='pending_highest'&&version===minor?1:1000000))*1000).toISOString()})),
        tags:{latest:labels.at(-1)},sourceUrl,respectLatest:true};
    const filteredResponse=applyDatasourceFilters(structuredClone(response),cfg);
    const releaseRows=filteredResponse.releases;
    const lookupCurrent=resolveCurrentVersion(dep.currentValue,locked,api,strategy,response.tags.latest,releaseRows);
    // Actual full lookup separately from this stage observation. The only
    // replaced method is the datasource's finite synthetic release result.
    memCache.init();active={name:dep.packageName,response};const before=intercepted;
    const output=(await lookupUpdates(pre)).unwrapOrThrow();
    if(intercepted!==before+1||output.skipReason==='internal-error'||output.warnings.length)throw Error('lookup did not consume exactly the synthetic response');
    if(output.currentVersion!==locked||output.fixedVersion!==locked)throw Error('final report did not retain observed lock');
    const intermediate=[],candidateChecks=[];
    if(lookupCurrent){
      const filtered=filterVersions(cfg,lookupCurrent,response.tags.latest,releaseRows,api).filter(r=>api.isCompatible(r.version,dep.currentValue));
      for(const candidate of filtered){
        const kind=classifyRelease(api,lookupCurrent,candidate.version);
        const effective=await resolveUpdateTypeConfig({...cfg,currentVersion:lookupCurrent,...candidate,newVersion:candidate.version},kind);
        const check=checkMinimumReleaseAge(effective,candidate.releaseTimestamp);
        candidateChecks.push({release:candidate.version,lookup_kind:kind,effective_age_seconds:check.minimumReleaseAgeMs/1000,pending:check.isPending});
      }
      const buckets=groupReleasesIntoBuckets(cfg,lookupCurrent,filtered,api);
      for(const [bucket,versions] of Object.entries(buckets)){
        const checked=await filterInternalChecks({...cfg,currentVersion:lookupCurrent},api,bucket,
          versions.sort((a,b)=>api.sortVersions(a.version,b.version)));
        if(!checked.release)continue;
        const update=await generateUpdate(cfg,dep.currentValue,api,'replace',locked,bucket,checked.release,new Set(labels));
        if(checked.pendingChecks)update.pendingChecks=true;
        if(checked.pendingReleases.length)update.pendingVersions=checked.pendingReleases.map(r=>r.version);
        intermediate.push({lookup_kind:classifyRelease(api,lookupCurrent,checked.release.version),final_type:update.updateType,
          bucket,release:checked.release.version,new_value:update.newValue,
          lockfile_update:update.isLockfileUpdate??false,pending:update.pendingChecks??false,
          pending_versions:update.pendingVersions??[],survives_noop:stripNoopUpdates(cfg,[update]).length===1});
      }
    }
    const projected=output.updates.map(u=>({type:u.updateType,bucket:u.bucket??null,new_value:u.newValue,
        release:u.newVersion??null,lockfile_update:u.isLockfileUpdate??false,pending:u.pendingChecks??false,
        pending_versions:u.pendingVersions??[]}));
    const pin=projected.filter(u=>u.type==='pin');
    if(lookupCurrent&&(pin.length!==1||pin[0].release!==lookupCurrent||pin[0].new_value!==lookupCurrent))throw Error('pin stage differs');
    const ordinary=projected.filter(u=>u.type!=='pin');
    const surviving=intermediate.filter(u=>u.survives_noop).map(u=>({type:u.final_type,bucket:u.bucket,new_value:u.new_value,
      release:u.release,lockfile_update:u.lockfile_update,pending:u.pending,pending_versions:u.pending_versions}));
    if(JSON.stringify(ordinary)!==JSON.stringify(surviving))throw Error('actual final lookup differs from surviving stage rows');
    rows.push({scenario,labels,finite_releases:response.releases.map(r=>({version:r.version,published:Math.floor(Date.parse(r.releaseTimestamp)/1000)})),lookup_current:lookupCurrent??null,final_current:output.currentVersion,
      pin:pin[0]??null,candidate_checks:candidateChecks,intermediate,ordinary,
      observed_lock_conflict:lookupCurrent!==locked,skip:output.skipReason??null});
  }
  projectRows.push({name:dep.depName,declared:dep.currentValue,locked,source_url:sourceUrl,versioning:cfg.versioning,strategy,rows});
 }
}finally{NpmDatasource.prototype.getReleases=realGet;memCache.reset();}
console.log(JSON.stringify({rows:projectRows,intercepted,rulesText}));
"""


def capture(root,public,sources):
    verify(root)
    raw_sources=sources.read_bytes()
    require(hashlib.sha256(raw_sources).hexdigest()==SOURCES_SHA)
    records=load(raw_sources)["rows"]
    inventory=load((ROOT/"fixtures/public-corpus.json").read_bytes())
    results=[]
    for project,(lock,names) in PROFILES.items():
        files=read_files(public/project,inventory[project]["files"])
        with TemporaryDirectory() as dirname:
            directory=Path(dirname)
            for key in ("package.json",lock):(directory/key).write_text(files[key])
            input_path=directory/"raw.json"
            input_path.write_text(json.dumps(dict(dir=dirname,raw=files["renovate.json5"],sourceRows=records,names=names,scenarios=SCENARIOS,now=NOW)))
            proc=subprocess.run(["node","--permission","--allow-fs-read=.",f"--allow-fs-read={directory}","--input-type=module","-e",PROBE],
                cwd=root,env={"PATH":os.environ["PATH"],"HOME":dirname,"TZ":"UTC","LOG_LEVEL":"fatal","RAW_STAGE_INPUT":str(input_path),"RENOVATE_X_IGNORE_RE2":"true"},
                capture_output=True,check=True,timeout=120)
        result=load(proc.stdout)
        require(result["intercepted"]==sum(len(d["rows"]) for d in result["rows"]))
        require(set(names)=={d["name"] for d in result["rows"]})
        require(digest(result["rulesText"])==COMPOSITE_PROFILES[project]["catalog_sha256"])
        results.append(dict(project=project,files={key:files[key] for key in ("renovate.json5","package.json",lock)},lock_path=lock,**result))
    return results


def summary(results):
    rows=[r for p in results for dep in p["rows"] for r in dep["rows"]]
    intermediate=[u for r in rows for u in r["intermediate"]]
    ordinary=[u for r in rows for u in r["ordinary"]]
    return dict(revision=REVISION,profiles=len(results),actual_declarations=sum(len(p["rows"]) for p in results),
        scenarios=len(rows),actual_lookup_calls=sum(p["intercepted"] for p in results),lookup_current_conflicts=sum(r["observed_lock_conflict"] for r in rows),
        pin_candidates=sum(r["pin"] is not None for r in rows),source_candidate_checks=sum(len(r["candidate_checks"]) for r in rows),intermediate_candidates=len(intermediate),final_ordinary_candidates=len(ordinary),
        stripped_same_value=sum(not r["survives_noop"] for r in intermediate),release_vs_literal_manifest_differences=sum(u["new_value"]!=u["release"] for u in ordinary),
        range_floor_target_differences=sum(u["new_value"].lstrip("^~")!=u["release"] for u in ordinary),
        explicit_lockfile_update_flags=sum(u["lockfile_update"] for u in ordinary),
        lookup_vs_final_kind_differences=sum(u["lookup_kind"]!=u["final_type"] for u in intermediate),native_checked=False,synthetic_catalog=True)


def arithmetic_control(project,dep,row):
    # Deliberately independent closed form for this finite canonical caret
    # source fixture. The actual upstream lookup first supplies the rows;
    # compare the distinct source-stage identities, not only a total count.
    core=lambda value:tuple(map(int,value.split('.')))
    text=lambda version:'.'.join(map(str,version))
    installed=core(dep["locked"]);floor=core(dep["declared"][1:])
    releases=[(core(r["version"]),r["published"]) for r in row["finite_releases"]]
    def admits(version):
        if version<floor:return False
        if floor[0]:return version[0]==floor[0]
        if floor[1]:return version[:2]==floor[:2]
        return version==floor
    satisfying=[v for v,_ in releases if admits(v)]
    lookup=satisfying[0] if len(satisfying)==1 else installed
    require(text(lookup)==row["lookup_current"])
    def replacement(target):
        leading=next((i for i,(old,new) in enumerate(zip(installed,target)) if old or new),None)
        if leading is not None and target[leading]>installed[leading]:
            return tuple(target[i] if i==leading else 0 for i in range(3))
        if any(new<old for old,new in zip(installed,target)):return target
        return installed
    def kind(current,target):
        return "major" if current[0]!=target[0] else "minor" if current[1]!=target[1] else "patch"
    grouped={"non-major":[],"major":[]}
    for version,published in releases:
        if version<=lookup:continue
        # This fixed Node fixture contains only major 26 and 27. At NOW
        # 26 is LTS and 27 is not; no unstable different major is allowed.
        if dep["versioning"]=="node" and version[0]!=26:continue
        pending=published is None or NOW-published<COMPOSITE_PROFILES[project]["age"]
        grouped["major" if kind(lookup,version)=="major" else "non-major"].append((version,pending))
    intermediate=[]
    for bucket,rows in grouped.items():
        if not rows:continue
        rows.sort();eligible=[v for v,pending in rows if not pending]
        selected=max(eligible) if eligible else rows[-1][0]
        fallback=not eligible
        pending_versions=[] if fallback else [text(v) for v,pending in rows if pending and v>selected]
        new_value='^'+text(replacement(selected))
        intermediate.append(dict(lookup_kind=kind(lookup,selected),final_type=kind(installed,selected),bucket=bucket,
            release=text(selected),new_value=new_value,lockfile_update=False,pending=fallback,pending_versions=pending_versions,
            survives_noop=new_value!=dep["declared"]))
    require(intermediate==row["intermediate"])


def validate(results):
    evidence=summary(results)
    expected={"profiles":2,"actual_declarations":5,"scenarios":29,"actual_lookup_calls":29,
        "lookup_current_conflicts":7,"pin_candidates":29,"source_candidate_checks":53,"intermediate_candidates":38,
        "final_ordinary_candidates":35,"stripped_same_value":3,"range_floor_target_differences":5,
        "explicit_lockfile_update_flags":0,"lookup_vs_final_kind_differences":0}
    require(all(evidence[key]==value for key,value in expected.items()))
    for project in results:
        for dep in project["rows"]:
            for row in dep["rows"]:arithmetic_control(project["project"],dep,row)
    rows={(dep["name"],r["scenario"]):r for p in results for dep in p["rows"] for r in dep["rows"]}
    require(rows["@types/node","sole_current_range"]["lookup_current"]=="26.6.11" and rows["@types/node","sole_current_range"]["final_current"]=="26.6.12")
    require(rows["@types/node","pending_highest"]["ordinary"][0]["release"]=="26.6.13" and rows["@types/node","pending_highest"]["ordinary"][0]["new_value"]=="^26.6.12")
    require(rows["@earendil-works/pi-coding-agent","lock_and_targets"]["ordinary"][0]["release"]=="1.12.0" and rows["@earendil-works/pi-coding-agent","lock_and_targets"]["ordinary"][0]["new_value"]=="^1.11.0")
    require(len([u for u in rows["eslint","lock_and_targets"]["intermediate"] if not u["survives_noop"]])==1)
    return evidence


def request_for(project,scenario,recommended):
    files=project["files"];lock=project["lock_path"]
    basis=dict(base=BASE,config_sha256=digest(files["renovate.json5"]),manifest_sha256=digest(files["package.json"]),
        lock_path=lock,lock_sha256=digest(files[lock]),rules_sha256=digest(project["rulesText"]),recommended_groups_sha256=digest(recommended))
    wanted=[];source={}
    for dep in project["rows"]:
        row=next((r for r in dep["rows"] if r["scenario"]==scenario),None)
        if row is None:continue
        wanted.append(dict(dep_type="devDependencies",dep_name=dep["name"],current_version=dep["locked"],
            source=dict(status="observed",url=dep["source_url"]),releases=row["finite_releases"]))
        source[dep["name"]]=(dep,row)
    require(wanted)
    return dict(schema=1,profile=dict(basis=dict(basis),config=files["renovate.json5"],manifest=files["package.json"],lock=files[lock],
        rules=project["rulesText"],recommended_groups=recommended),observed=dict(basis=dict(basis),origin="synthetic_finite",now=NOW,declarations=wanted)),source


def invoke(binary,request,valid=True):
    proc=subprocess.run([binary,"inspect-best-practices-raw-pin-stage"],input=json.dumps(request).encode(),env={},capture_output=True,timeout=45,check=False)
    if not valid:
        require(proc.returncode!=0 and not proc.stdout);return None
    if proc.returncode!=0:raise ValueError("native raw pin stage rejected the verified finite input")
    require(not proc.stderr)
    return load(proc.stdout)


def compare_native(report,source):
    require(report["finite_named_raw_stage_complete"])
    require(not any(report[k] for k in ("full_config_supported","full_repository_plan","registry_availability_verified","artifact_complete","executable")))
    actual={d["key"]["dep_name"]:d for d in report["declarations"]}
    require(set(actual)==set(source))
    for name,(dep,expected) in source.items():
        row=actual[name]
        require(row["stage_status"]=="complete_source_stage_review" and not row["executable"])
        require(row["key"]["dependency"]["current"]==dep["declared"] and row["actual_locked"]==row["reported_current"]==expected["final_current"]==dep["locked"])
        require(row["lookup_current"]==expected["lookup_current"] and row["lookup_conflicts_installed_lock"]==expected["observed_lock_conflict"])
        require(row["lookup_current_in_finite_catalog"]==(expected["lookup_current"] in expected["labels"]))
        require(row["versioning"]==dep["versioning"] and row["configured_range_strategy"]=="pin" and row["ordinary_range_strategy"]=="replace")
        require(row["pin"]["source_pin_value"]==expected["pin"]["new_value"] and row["pin"]["release"]==expected["pin"]["release"])
        require(row["pin"]["conflicts_installed_lock"]==expected["observed_lock_conflict"] and row["pin"]["age_exempt"] and not row["pin"]["executable"])
        candidate_checks={c["release"]:{k:c[k] for k in ("release","lookup_kind","effective_age_seconds","pending")} for c in row["candidates"] if c["status"] in ("eligible","pending")}
        require(candidate_checks=={c["release"]:c for c in expected["candidate_checks"]})
        normalized=[]
        for intermediate in row["intermediate"]:
            require(not intermediate["executable"] and intermediate["range_floor_target_equal"]==(intermediate["manifest_value"].lstrip("^~")==intermediate["release"]))
            target=tuple(map(int,intermediate["release"].split('.')));locked=tuple(map(int,dep["locked"].split('.')))
            require(intermediate["target_relation_to_actual_lock"]==("advance" if target>locked else "older" if target<locked else "same"))
            normalized.append(dict(lookup_kind=intermediate["lookup_kind"],final_type=intermediate["final_type"],bucket=intermediate["bucket"],
                release=intermediate["release"],new_value=intermediate["manifest_value"],lockfile_update=intermediate["explicit_lockfile_update"],
                pending=intermediate["pending"],pending_versions=intermediate["pending_versions"],survives_noop=intermediate["survives_noop"]))
        require(normalized==expected["intermediate"])
        final=[{k:v for k,v in normalized[index].items() if k not in ("lookup_kind","survives_noop","final_type")} | {"type":normalized[index]["final_type"]}
               for index in row["final_ordinary_indices"]]
        require(final==expected["ordinary"])
    return len(actual)


def native(binary,root,results):
    source_evidence=validate(results)
    recommended=(root/"lib/data/monorepo.json").read_text()
    checked=0;negative=0
    for project in results:
        for scenario in SCENARIOS:
            request,source=request_for(project,scenario,recommended)
            report=invoke(binary,request);checked+=compare_native(report,source)
            if scenario=="lock_and_targets":
                permuted=copy.deepcopy(request);permuted["observed"]["declarations"].reverse()
                for obs in permuted["observed"]["declarations"]:obs["releases"].reverse()
                require(invoke(binary,permuted)==report)
                for mutation in ("basis","locked","peer","duplicate","timestamp_field","foreign","rules","trusted"):
                    bad=copy.deepcopy(request)
                    obs=bad["observed"]["declarations"][0]
                    if mutation=="basis":bad["observed"]["basis"]["base"]="b"*40
                    elif mutation=="locked":obs["current_version"]="0.0.1"
                    elif mutation=="peer":obs["dep_type"]="peerDependencies"
                    elif mutation=="duplicate":obs["releases"].append(copy.deepcopy(obs["releases"][0]))
                    elif mutation=="timestamp_field":del obs["releases"][0]["published"]
                    elif mutation=="foreign":obs["dep_name"]="not-in-manifest"
                    elif mutation=="rules":
                        bad["profile"]["rules"]+=" "
                        for key in ("profile","observed"):bad[key]["basis"]["rules_sha256"]=digest(bad["profile"]["rules"])
                    else:bad["trusted"]={"automerge":True}
                    invoke(binary,bad,valid=False);negative+=1
                missing=copy.deepcopy(request);missing["observed"]["declarations"][0]["releases"]=[]
                missing_out=invoke(binary,missing)
                require(not missing_out["finite_named_raw_stage_complete"] and any(d["stage_status"]=="held_missing_finite_release_catalog" and d["pin"] is None and d["reported_current"] is None for d in missing_out["declarations"]))
                unknown=copy.deepcopy(request);unknown["observed"]["declarations"][0]["source"]={"status":"unobserved"}
                unknown_out=invoke(binary,unknown)
                require(not unknown_out["finite_named_raw_stage_complete"] and not unknown_out["executable"])
                negative+=2
    require(checked==source_evidence["scenarios"])
    return source_evidence|dict(native_checked=True,actual_stage_comparisons=checked,negative_controls=negative,source_native_differences=0)

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path);parser.add_argument("public",type=Path)
    parser.add_argument("--sources",type=Path,default=ROOT/"fixtures/best-practices-audit/public-npm-current-sources.reference.json")
    parser.add_argument("--binary",type=Path)
    args=parser.parse_args()
    try:
        results=capture(args.root,args.public,args.sources)
        answer=native(args.binary.resolve(strict=True),args.root,results) if args.binary else validate(results)
        print(json.dumps(answer,sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit("fixed raw pin-stage source comparison unavailable")

if __name__=="__main__":main()
