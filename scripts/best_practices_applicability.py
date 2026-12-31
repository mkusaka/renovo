"""Audit applied and unresolved full pinned best-practices policy rules.

Source reporting only. Inputs are the two digest-pinned public policies and
their actual manifests/locks/workflow, with explicitly synthetic candidates.
No package registry, remote source lookup or native execution is done.
"""
import argparse
from collections import Counter
from datetime import datetime
from urllib.parse import quote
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
from capture_public_npm_current_sources import PAIRS, REGISTRY, safe_field

PROBE = r"""
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {mock} from 'node:test';
import {isDeepStrictEqual} from 'node:util';
import json5 from 'json5';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig,mergeChildConfig,applyDatasourceDefaultConfig} from './lib/config/index.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {extractAllPackageFiles as npmExtract} from './lib/modules/manager/npm/extract/index.ts';
import {extractPackageFile as actionsExtract} from './lib/modules/manager/github-actions/extract.ts';
import {extractPackageFile as regexExtract} from './lib/modules/manager/custom/regex/index.ts';
import {extractPackageFile as jsonataExtract} from './lib/modules/manager/custom/jsonata/index.ts';
import {matchRegexOrGlobList} from './lib/util/string-match.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {getDefaultVersioning} from './lib/modules/datasource/common.ts';
import {getDependency as npmGetDependency} from './lib/modules/datasource/npm/get.ts';
import {addMetaData} from './lib/modules/datasource/metadata.ts';
import * as versioning from './lib/modules/versioning/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import matchers from './lib/util/package-rules/matchers.ts';
import {classifyRelease} from './lib/workers/repository/process/lookup/update-type.ts';
import {resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';

const {dir,raw,workflow,files,sourceRecords}=JSON.parse(readFileSync(process.env.AUDIT_INPUT,'utf8'));
GlobalConfig.set({localDir:dir});
mock.timers.enable({apis:['Date'],now:1798761600000});
const original=json5.parse(raw);
const {config:resolved}=await resolveConfigPresets(original);
const full=mergeChildConfig(getConfig(),resolved);
const rules=resolved.packageRules;
const isSelector=k=>k.startsWith('match')||k.startsWith('exclude');
const effectKeys=rule=>Object.keys(rule).filter(k=>!isSelector(k)&&k!=='description').sort();
const selectorKeys=rule=>Object.keys(rule).filter(isSelector).sort();
const canonical=x=>Array.isArray(x)?x.map(canonical):x&&typeof x==='object'?
  Object.fromEntries(Object.keys(x).sort().map(k=>[k,canonical(x[k])])):x;
const digest=x=>createHash('sha256').update(JSON.stringify(canonical(x))).digest('hex');
const catalog=rules.map((r,i)=>({index:i,sha256:digest(r),selectors:selectorKeys(r),effects:effectKeys(r),update_types:r.matchUpdateTypes??[]}));
const allEffects=[...new Set(catalog.flatMap(r=>r.effects))].sort();
const sources=new Map();
for(const row of sourceRecords){
  const id=row.name+'@'+row.version;
  let sourceUrl=null,sourceDirectory=null;
  if(row.status==='observed'){
    // Exact version REST metadata is represented as a one-version mock
    // packument only to exercise pinned source extraction/normalization.
    // This is NOT evidence for the actual package-level/latest metadata.
    const endpoint='https://example.invalid/';
    const http={getJson:async (url,opts,schema)=>{
      if(!url.startsWith(endpoint)||decodeURIComponent(url.slice(endpoint.length))!==row.name)
        throw Error('Unexpected intercepted npm request');
      return {body:schema.parse({name:row.name,versions:{[row.version]:row.source_fields},
         'dist-tags':{latest:row.version}}),headers:{'cache-control':'public'}};
    }};
    const result=await npmGetDependency(http,endpoint,row.name);
    if(!result||result.releases.length!==1||result.releases[0].version!==row.version)
      throw Error('version source normalization differs');
    addMetaData(result,'npm',row.name);
    sourceUrl=result.sourceUrl??null;
    sourceDirectory=result.sourceDirectory??null;
  }
  sources.set(id,{name:row.name,version:row.version,observed_at:row.observed_at,
     raw_sha256:row.raw_sha256??null,source_metadata_status:row.status==='observed'?
       (sourceUrl?'observed_present':'observed_absent'):row.status,
     source_url:sourceUrl,source_directory:sourceDirectory,
     scope:'exact_current_version_only_not_packument_or_target'});
}
const strip=c=>{const r={...c};delete r.packageRules;return r;};
async function actualMatch(config,rule){
  for(const matcher of matchers){
    const result=await matcher.matches(config,rule);
    if(result!==undefined&&result!==null&&!result)return false;
  }
  return true;
}
function missingSelectors(config,rule,stage,sourceKnown){
  const missing=[];
  if(rule.matchSourceUrls&&!config.sourceUrl&&!sourceKnown)missing.push('matchSourceUrls');
  if(rule.matchCurrentAge&&!config.currentVersionTimestamp)missing.push('matchCurrentAge');
  if(rule.matchRegistryUrls&&!config.registryUrls?.length&&!config.defaultRegistryUrls?.length)missing.push('matchRegistryUrls');
  if(rule.matchCurrentVersion&&!config.lockedVersion&&!config.currentVersion&&
      !versioning.get(config.versioning).isVersion(config.currentValue))missing.push('matchCurrentVersion');
  if(rule.matchNewValue&&stage==='update-type'&&!config.newValue)missing.push('matchNewValue');
  // JSONata can read arbitrary fields, including unresolved observations.
  // Mark a false result as conditional rather than guessing its dependencies.
  if(rule.matchJsonata&&(!config.sourceUrl||!config.currentVersionTimestamp))missing.push('matchJsonata');
  if(rule.matchConfidence)missing.push('matchConfidence');
  return missing;
}
async function trace(input,stage,sourceKnown=false){
  let working=strip(input);
  const applied=[], conditional=[];
  for(let i=0;i<rules.length;i++){
    const rule=rules[i];
    const matched=await actualMatch(working,rule);
    const missing=missingSelectors(working,rule,stage,sourceKnown);
    if(missing.length){
      const partial={...rule};
      for(const key of missing)delete partial[key];
      if(await actualMatch(working,partial))conditional.push({index:i,missing,currently_matched:matched});
    }
    if(!matched)continue;
    applied.push(i);
    working=strip(await applyPackageRules({...working,packageRules:[rule]},stage));
  }
  const actual=await applyPackageRules({...input,packageRules:rules},stage);
  if(!isDeepStrictEqual(working,strip(actual)))throw Error('ordered rule trace differs from actual full application');
  const active=new Set(applied.flatMap(i=>catalog[i].effects));
  const values=Object.fromEntries([...active].sort().filter(key=>Object.hasOwn(actual,key))
                         .map(key=>[key,actual[key]]));
  return {config:actual,audit:{applied,conditional,values:canonical(values)}};
}
const observations=[];
const npm=await npmExtract(getManagerConfig(full,'npm'),['package.json']);
for(const p of npm)for(const dep of p.deps)observations.push({manager:'npm',file:p.packageFile,dep});
if(workflow){
  for(const dep of (await actionsExtract(workflow,'.github/workflows/ci.yml',getManagerConfig(full,'github-actions')))?.deps??[])
    observations.push({manager:'github-actions',file:'.github/workflows/ci.yml',dep});
}
const customManagerInventory=[];
for(const manager of resolved.customManagers??[]){
  const customType=manager.customType;
  const selected=files.filter(file=>matchRegexOrGlobList(file,manager.managerFilePatterns??[]));
  let extracted=0;
  const fn=customType==='regex'?regexExtract:customType==='jsonata'?jsonataExtract:null;
  if(fn)for(const file of selected){
    const r=await fn(readFileSync(dir+'/'+file,'utf8'),file,manager);
    for(const dep of r?.deps??[]){observations.push({manager:'custom.'+customType,file,dep});extracted++;}
  }
  customManagerInventory.push({type:customType,patterns:manager.managerFilePatterns??[],matched_files:selected,
                              extracted,unsupported_extractor:!fn});
}
const out=[];
for(const {manager,file,dep} of observations){
  normalizeDepNames(dep);
  const sourceVersion=dep.datasource==='npm'?(dep.lockedVersion??
       (/^[0-9]+\.[0-9]+\.[0-9]+$/.test(dep.currentValue??'')?dep.currentValue:null)):null;
  const observedSource=sourceVersion?sources.get(dep.packageName+'@'+sourceVersion):null;
  const actual={manager,file,datasource:dep.datasource??null,name:dep.depName??null,
    package:dep.packageName??null,dep_type:dep.depType??null,current_value:dep.currentValue??null,
    locked_version:dep.lockedVersion??null,current_digest:dep.currentDigest??null,
    extract_skip:dep.skipReason??null,source_observation:dep.sourceUrl??null,exact_current_basis:sourceVersion?(dep.lockedVersion?'locked_version':'literal_declaration'):null,exact_version_source:observedSource??null};
  if(dep.skipReason){out.push({actual,pre:null,variants:[]});continue;}
  let initial=applyDatasourceDefaultConfig(mergeChildConfig(getManagerConfig(full,manager),{...dep,packageFile:file}));
  initial.versioning??=getDefaultVersioning(initial.datasource);
  // Use the fully resolved public rule order; manager scopes are recorded
  // separately, and these two policies have no manager-nested rule arrays.
  if(!isDeepStrictEqual(initial.packageRules,rules))throw Error('manager rule order differs');
  const pre=await trace(initial,'pre-lookup',!!dep.sourceUrl);
  const sourceProfiles=[{label:'source_unobserved',source:dep.sourceUrl??undefined,known:!!dep.sourceUrl}];
  if(observedSource?.source_metadata_status?.startsWith('observed_')){
    sourceProfiles.push({label:'npm_exact_current_metadata',source:observedSource.source_url??undefined,known:true});
  }
  if(manager==='github-actions'&&dep.datasource==='github-tags'){
    sourceProfiles.push({label:'github_identity_derived',source:'https://github.com/'+dep.packageName,known:true});
  }
  const variants=[];
  for(const {label,source,known} of sourceProfiles){
    const lookup=await trace({...pre.config,sourceUrl:source},'source-url',known);
    const cfg=lookup.config;
    const api=versioning.get(cfg.versioning);
    const observedCurrent=dep.lockedVersion??(api.isVersion(dep.currentValue)?dep.currentValue:null);
    const numeric=observedCurrent?.match(/^(v?)([0-9]+)\.([0-9]+)\.([0-9]+)$/);
    const candidates=[];
    if(numeric){
      const [prefix,major,minor,patch]=[numeric[1],...numeric.slice(2).map(Number)];
      for(const target of [
        prefix+[major,minor,patch+1].join('.'),
        prefix+[major,minor+1,0].join('.'),
        prefix+[major+1,0,0].join('.')
      ]){
        if(!api.isVersion(target)||!api.isGreaterThan(target,observedCurrent))continue;
        const kind=classifyRelease(api,observedCurrent,target);
        const strategy=resolveRangeStrategy(cfg);
        const newValue=strategy===null?null:api.getNewValue({currentValue:dep.currentValue,
                      currentVersion:observedCurrent,newVersion:target,rangeStrategy:strategy});
        candidates.push({kind,target,newValue,strategy});
      }
    }
    if(dep.currentDigest)candidates.push({kind:'digest',target:observedCurrent,newValue:dep.currentValue,strategy:null});
    if(!candidates.length)candidates.push({kind:null,target:null,newValue:null,strategy:null});
    for(const candidate of candidates){
      const {kind,target,newValue,strategy}=candidate;
      let update=null;
      if(kind){
        const candidateInput={...cfg,currentVersion:observedCurrent,newVersion:target,
                              ...(newValue===null?{}:{newValue})};
        const scoped=mergeChildConfig({...candidateInput,updateType:kind},candidateInput[kind]);
        const traced=await trace(scoped,'update-type',known);
        const actualConfig=await resolveUpdateTypeConfig(candidateInput,kind);
        if(!isDeepStrictEqual(strip(traced.config),strip(actualConfig)))throw Error('update-type trace differs');
        update={...traced.audit,versioning:traced.config.versioning,
                range_strategy:traced.config.rangeStrategy,
                group_name:traced.config.groupName??null};
      }
      variants.push({source_profile:label,source_url:source??null,source_known_in_context:known,observed_current:observedCurrent,
        lookup:lookup.audit,synthetic:{kind,target,new_value:newValue,range_strategy:strategy},update});
    }
  }
  out.push({actual,pre:pre.audit,pre_versioning:pre.config.versioning,variants});
}
console.log(JSON.stringify({catalog_sha256:digest(rules),rules:catalog,
  root_keys:Object.keys(resolved).sort(),root_values:canonical(Object.fromEntries(Object.entries(resolved)
    .filter(([key])=>key!=='packageRules'&&key!=='customManagers'))),
  custom_managers:customManagerInventory,
  dependencies:out,all_effects:allEffects}));
"""


def source_records():
    fixture = ROOT / "fixtures/best-practices-audit/public-npm-current-sources.reference.json"
    data = load(fixture.read_bytes())
    require(data["schema"] == 1 and [(r["name"], r["version"]) for r in data["rows"]] == list(PAIRS))
    for row in data["rows"]:
        require(row["endpoint"] == REGISTRY + quote(row["name"], safe="@") + "/" + row["version"])
        require(datetime.fromisoformat(row["observed_at"]).utcoffset().total_seconds() == 0)
        if row["status"] == "observed":
            require(row["http_status"] == 200 and isinstance(row["byte_count"], int)
                    and 0 < row["byte_count"] <= 2_000_000
                    and len(row["raw_sha256"]) == 64
                    and all(c in "0123456789abcdef" for c in row["raw_sha256"])
                    and set(row["source_fields"]) <= {"repository", "homepage"}
                    and all(safe_field(v) for v in row["source_fields"].values()))
    return data["rows"]


def capture(root, public):
    verify(root)
    inventory = load((ROOT / "fixtures/public-corpus.json").read_bytes())
    records = source_records()
    results = {}
    for name in (ESLINT, PI):
        files = read_files(public / name, inventory[name]["files"])
        with TemporaryDirectory() as dirname:
            directory = Path(dirname)
            for file, body in files.items():
                path = directory / file
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(body)
            probe_input = directory / "audit-input.json"
            probe_input.write_text(json.dumps(dict(dir=dirname, raw=files["renovate.json5"],
                    workflow=files.get(".github/workflows/ci.yml"), files=list(files), sourceRecords=records)))
            proc = subprocess.run(
                ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={directory}", "--input-type=module", "-e", PROBE],
                cwd=root,
                env={"PATH": os.environ["PATH"], "HOME": dirname, "TZ": "UTC", "LOG_LEVEL": "fatal",
                     "AUDIT_INPUT": str(probe_input), "RENOVATE_X_IGNORE_RE2": "true"},
                capture_output=True, check=True, timeout=240)
        result = load(proc.stdout)
        results[name] = result
    return results


# These categories refer to bounded native evidence, not integrated full-rule
# compatibility. Unknown keys stay visible; they never become supported because
# some other key of the same rule is implemented.
CANDIDATE_COMPONENTS = {
    "groupName", "groupSlug", "groupSingleUpdates", "minimumGroupSize",
    "separateMajorMinor", "separateMultipleMajor", "separateMultipleMinor",
    "separateMinorPatch", "minimumReleaseAge", "minimumReleaseAgeBuffer",
    "minimumReleaseAgeBehaviour", "rangeStrategy", "allowedVersions",
    "enabled", "ignoreUnstable", "schedule", "ignorePaths", "nuget.ignorePaths",
}
SEPARATE_COMPONENTS = {
    "automerge", "automergeType", "platformAutomerge", "dependencyDashboard",
    "dependencyDashboardApproval", "prConcurrentLimit", "prHourlyLimit",
    "commitBodyTable", "postUpdateOptions", "lockFileMaintenance",
    "configMigration", "replacementName", "replacementVersion",
    "replacementApproach", "abandonmentThreshold", "pinDigests",
    "internalChecksFilter", "npm.minimumReleaseAgePackageManager",
    "versioning", "customManagers",
}
BOUNDED_SELECTORS = {
    "matchManagers", "matchDatasources", "matchPackageNames", "matchDepNames",
    "matchDepTypes", "matchUpdateTypes", "matchFileNames", "matchSourceUrls",
    "matchCategories", "matchCurrentVersion", "matchCurrentValue",
    "matchCurrentAge", "matchJsonata",
}
NON_EFFECT_KEYS = {"$schema", "description", "packageRules"}


def effect_classes(keys):
    keys = set(keys)
    return dict(bounded_candidate_components=sorted(keys & CANDIDATE_COMPONENTS),
                separate_or_readonly_components=sorted(keys & SEPARATE_COMPONENTS),
                unmodeled_effect_keys=sorted(keys - CANDIDATE_COMPONENTS - SEPARATE_COMPONENTS))


def root_effects(result):
    keys = []
    for key in result["root_keys"]:
        if key in NON_EFFECT_KEYS:
            continue
        if key in {"npm", "nuget"}:
            keys.extend(f"{key}.{nested}" for nested in result["root_values"][key])
        else:
            keys.append(key)
    return keys


def summarize(result):
    matched, conditional = set(), set()
    baseline_match, baseline_conditional = set(), set()
    exact_source_match, exact_source_conditional = set(), set()
    exact_source_statuses = Counter()
    observed_effects, conditional_effects = Counter(), Counter()
    matched_selectors, tentative_selectors, uncertain_reasons = Counter(), Counter(), Counter()
    rows, variants, synthetic = [], 0, 0
    for item in result["dependencies"]:
        local_match, local_conditional = set(), set()
        audits = [item["pre"]] if item["pre"] is not None else []
        if item["pre"] is not None:
            baseline_match.update(item["pre"]["applied"])
            baseline_conditional.update(r["index"] for r in item["pre"]["conditional"])
        source = item["actual"]["exact_version_source"]
        if source:
            exact_source_statuses.update([source["source_metadata_status"]])
        candidates = []
        for variant in item["variants"]:
            variants += 1
            audits.append(variant["lookup"])
            scoped = [variant["lookup"]]
            if variant["update"] is not None:
                scoped.append(variant["update"])
            if variant["source_profile"] == "source_unobserved":
                for audit in scoped:
                    baseline_match.update(audit["applied"])
                    baseline_conditional.update(r["index"] for r in audit["conditional"])
            if variant["source_profile"] == "npm_exact_current_metadata":
                for audit in scoped:
                    exact_source_match.update(audit["applied"])
                    exact_source_conditional.update(r["index"] for r in audit["conditional"])
            if variant["update"] is not None:
                synthetic += 1
                audits.append(variant["update"])
            candidates.append(dict(source_profile=variant["source_profile"], source_known_in_context=variant["source_known_in_context"],
                                   observed_current=variant["observed_current"],
                                   synthetic=variant["synthetic"],
                                   effective_versioning=(variant["update"] or {}).get("versioning"),
                                   effective_group=(variant["update"] or {}).get("group_name")))
        for audit in audits:
            for index in audit["applied"]:
                matched.add(index)
                local_match.add(index)
                observed_effects.update(result["rules"][index]["effects"])
                matched_selectors.update(result["rules"][index]["selectors"])
            for candidate in audit["conditional"]:
                index = candidate["index"]
                conditional.add(index)
                local_conditional.add(index)
                conditional_effects.update(result["rules"][index]["effects"])
                tentative_selectors.update(result["rules"][index]["selectors"])
                uncertain_reasons.update(candidate["missing"])
        active = {effect for index in local_match for effect in result["rules"][index]["effects"]}
        tentative = {effect for index in local_conditional for effect in result["rules"][index]["effects"]}
        active_selectors = {key for index in local_match for key in result["rules"][index]["selectors"]}
        conditional_selectors = {key for index in local_conditional for key in result["rules"][index]["selectors"]}
        rows.append(dict(actual=item["actual"], pre_versioning=item.get("pre_versioning"),
                         matched_rule_indices=sorted(local_match),
                         conditional_rule_count=len(local_conditional),
                         conditional_effects=sorted(tentative),
                         active_selector_keys=sorted(active_selectors),
                         conditional_selector_keys=sorted(conditional_selectors),
                         unmodeled_selector_keys=sorted((active_selectors | conditional_selectors) - BOUNDED_SELECTORS),
                         **effect_classes(active), candidates=candidates, integrated_native_candidate_complete=False))
    types = Counter(str(t) for row in result["rules"] for t in row["update_types"])
    probed = {row["synthetic"]["kind"] for item in result["dependencies"] for row in item["variants"]}
    unprobed = sorted(set(types) - probed)
    keys = root_effects(result)
    return dict(rules=len(result["rules"]), catalog_sha256=result["catalog_sha256"], actual_dependencies=len(rows),
                variants_including_unresolved=variants,
                synthetic_update_variants=synthetic, matched_rules=len(matched), conditional_rules=len(conditional),
                matched_rule_indices=sorted(matched), conditional_rule_indices=sorted(conditional),
                baseline_matched_rules=len(baseline_match), baseline_conditional_rules=len(baseline_conditional),
                exact_source_statuses=dict(sorted(exact_source_statuses.items())),
                exact_current_source_matched_rules=len(exact_source_match),
                exact_current_source_conditional_rules=len(exact_source_conditional),
                exact_current_source_matched_rule_indices=sorted(exact_source_match),
                exact_current_source_conditional_rule_indices=sorted(exact_source_conditional),
                matched_effects=dict(sorted(observed_effects.items())),
                conditional_effects=dict(sorted(conditional_effects.items())),
                matched_selectors=dict(sorted(matched_selectors.items())),
                conditional_selectors=dict(sorted(tentative_selectors.items())),
                conditional_reasons=dict(sorted(uncertain_reasons.items())),
                matched_effect_classes=effect_classes(observed_effects),
                conditional_effect_classes=effect_classes(conditional_effects),
                root_keys=result["root_keys"], root_effect_classes=effect_classes(keys),
                root_effect_values={key:value for key,value in result["root_values"].items() if key not in NON_EFFECT_KEYS},
                unprobed_update_type_selectors=unprobed,
                custom_manager_count=len(result["custom_managers"]),
                custom_managers=result["custom_managers"], dependencies=rows,
                full_config_supported=False, native_plan_complete=False)


def check_results(results):
    require(set(results) == {ESLINT, PI})
    for name, expected in [(ESLINT, (793, 17)), (PI, (796, 13))]:
        report = results[name]
        require((len(report["rules"]), len(report["dependencies"])) == expected)
        require(all(rule["index"] == index for index, rule in enumerate(report["rules"])))
    # The original Pi lock is not the manifest's lower bound.
    deps = results[PI]["dependencies"]
    actual = [item for item in deps if item["actual"]["name"] == "@types/node" and item["actual"]["dep_type"] == "devDependencies"]
    require(len(actual) == 1 and actual[0]["actual"]["locked_version"] == "26.6.12"
            and actual[0]["actual"]["current_value"] == "^26.6.11"
            and actual[0]["pre_versioning"] == "node")
    require(len([item for item in deps if item["actual"]["extract_skip"]]) == 2)
    expected_counts = {ESLINT: 14, PI: 6}
    for name, count in expected_counts.items():
        evidence = [item["actual"]["exact_version_source"] for item in results[name]["dependencies"]
                    if item["actual"]["exact_version_source"] is not None]
        require(len(evidence) == count and all(row["source_metadata_status"] == "observed_present" for row in evidence))

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("public", type=Path)
    parser.add_argument("--detailed", action="store_true")
    parser.add_argument("--check-reference", action="store_true")
    args = parser.parse_args()
    try:
        results = capture(args.root, args.public)
        check_results(results)
        summary = dict(revision=REVISION, projects={name:summarize(result) for name,result in results.items()})
        if args.check_reference:
            reference = ROOT / "fixtures/best-practices-audit/best-practices-applicability.reference.json"
            require(load(reference.read_bytes()) == summary)
            print(json.dumps(dict(revision=REVISION, projects=len(results),
                 source_traces=sum(item["synthetic_update_variants"] for item in summary["projects"].values()),
                 full_config_supported=False, native_plan_complete=False)))
        else:
            print(json.dumps(dict(revision=REVISION, projects=results) if args.detailed else summary, sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("full best-practices applicability audit failed or unavailable")


if __name__ == "__main__":
    main()
