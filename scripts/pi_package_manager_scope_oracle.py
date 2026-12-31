"""Actual Pi pnpm packageManager identity under full raw profile, finite source only."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from best_practices_composite_oracle import PROFILES, ROOT, SOURCES_SHA, digest
from best_practices_oracle import PI,equal
from compare import REVISION,load,require
from groups_oracle import verify
from public_corpus import read_files
from public_pi_digest import AGE

NOW=1798761600
CURRENT='12.26.0'
SCENARIOS=('unchanged','patch_missing','patch_before','patch_at','patch_after','highest_pending_minor','all_nonmajor_pending','minor_and_pending_major','current_missing','prerelease_latest','latest_tag_lower','with_dev_ready','latest_observed_absent','latest_older_than_current','deprecated_targets_clean_current','deprecated_current','current_absent_deprecated_targets','unstable_targets','unstable_current')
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
import {extractAllPackageFiles} from './lib/modules/manager/npm/extract/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {getDefaultVersioning} from './lib/modules/datasource/common.ts';
import {NpmDatasource} from './lib/modules/datasource/npm/index.ts';
import {getDependency as npmGetDependency} from './lib/modules/datasource/npm/get.ts';
import {addMetaData} from './lib/modules/datasource/metadata.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {calculateMinimumReleaseAgeMs,calculatePackageManagerMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {flattenUpdates} from './lib/workers/repository/updates/flatten.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';
import {updateDependency} from './lib/modules/manager/npm/update/dependency/index.ts';
import {getPnpmLock, resolvePnpmConstraint, getConstraintFromLockFile} from './lib/modules/manager/npm/extract/pnpm.ts';
import {getPackageManagerVersion} from './lib/modules/manager/npm/post-update/utils.ts';
import {loadPackageJson} from './lib/modules/manager/npm/utils.ts';
import {isTool} from './lib/modules/manager/npm/dep-types.ts';
import {parseYaml} from './lib/util/yaml.ts';
import * as memCache from './lib/util/cache/memory/index.ts';
const {dir,raw,manifest,sourceRows,now,age,current,scenarios}=JSON.parse(readFileSync(process.env.PM_STAGE_INPUT,'utf8'));
GlobalConfig.set({localDir:dir});Settings.defaultZone='utc';Settings.now=()=>now*1000;mock.timers.enable({apis:['Date'],now:now*1000});
const {config:resolved}=await resolveConfigPresets(json5.parse(raw));
const full=mergeChildConfig({...getConfig(),semanticCommits:'disabled',errors:[],warnings:[]},resolved);
const canonical=x=>Array.isArray(x)?x.map(canonical):x&&typeof x==='object'?Object.fromEntries(Object.keys(x).sort().map(k=>[k,canonical(x[k])])):x;
const rawRulesText=JSON.stringify(canonical(resolved.packageRules));const catalogDigest=createHash('sha256').update(rawRulesText).digest('hex');
const manager=getManagerConfig(full,'npm');
const [file]=await extractAllPackageFiles(manager,['package.json']);
for(const dep of file.deps)normalizeDepNames(dep);
const pm=file.deps.find(d=>d.depType==='packageManager');const dev=file.deps.find(d=>d.depType==='devDependencies'&&d.depName==='oxlint');
if(!pm||pm.depName!=='pnpm'||pm.packageName!=='pnpm'||pm.datasource!=='npm'||pm.currentValue!==current||pm.skipReason||!isTool(pm)||!dev||dev.skipReason||dev.currentValue!=='1.96.0')throw Error('original packageManager identity drift');
const pkg=await loadPackageJson('.');const declaredRuntime=getPackageManagerVersion('pnpm',pkg);const fallbackRuntime=await getConstraintFromLockFile('pnpm-lock.yaml');
const configuredRuntime=await resolvePnpmConstraint(manager,'pnpm-lock.yaml',()=>declaredRuntime);const lock=await getPnpmLock('pnpm-lock.yaml');
if(declaredRuntime!==current||configuredRuntime!==current||file.managerData?.pnpmLockFile!=='pnpm-lock.yaml')throw Error('runtime/lock identity drift');
const rawLock=readFileSync(dir+'/pnpm-lock.yaml','utf8');const docs=parseYaml(rawLock);const env=docs[0],project=docs.at(-1);
const tool=env.importers?.['.']?.packageManagerDependencies?.pnpm;const toolSnapshot=env.snapshots?.['pnpm@'+current];
const toolGraph={documents:docs.length,tool_lock_file_version:env.lockfileVersion,project_lock_file_version:project.lockfileVersion,
 tool_specifier:tool?.specifier??null,tool_version:tool?.version??null,tool_package_records:Object.keys(env.packages??{}).length,
 tool_snapshot_records:Object.keys(env.snapshots??{}).length,tool_platform_dependencies:Object.keys(toolSnapshot?.optionalDependencies??{}).length,
 project_has_tool_importer:!!project.importers?.['.']?.packageManagerDependencies?.pnpm,
 last_document_extracted_lock_version:lock.lockfileVersion??null,pm_locked_version:pm.lockedVersion??null};
const sources=new Map();
for(const row of sourceRows){
 if(row.status!=='observed'||!['pnpm','oxlint'].includes(row.name))continue;
 const endpoint='https://example.invalid/';const metadata=await npmGetDependency({getJson:async(url,opts,schema)=>{
  if(!url.startsWith(endpoint)||decodeURIComponent(url.slice(endpoint.length))!==row.name)throw Error('unexpected metadata identity');
  return {body:schema.parse({name:row.name,versions:{[row.version]:row.source_fields},'dist-tags':{latest:row.version}}),headers:{'cache-control':'public'}};
 }},endpoint,row.name);
 if(!metadata||metadata.releases.length!==1||metadata.releases[0].version!==row.version)throw Error('source metadata identity drift');
 addMetaData(metadata,'npm',row.name);sources.set(row.name+'@'+row.version,metadata.sourceUrl??null);
}
let active=null,calls=0;const realGet=NpmDatasource.prototype.getReleases;
NpmDatasource.prototype.getReleases=async function(config){if(!active||config.packageName!==active.name)throw Error('unexpected mocked datasource lookup');calls++;return structuredClone(active.response);};
function release(version,seconds,deprecated=null,stable=null){return {version,...(seconds===null?{}:{releaseTimestamp:new Date((now-seconds)*1000).toISOString()}),...(deprecated===null?{}:{isDeprecated:deprecated}),...(stable===null?{}:{isStable:stable})};}
function projection(u){return {name:u.depName??null,dep_type:u.depType??null,type:u.updateType,bucket:u.bucket??null,current_value:u.currentValue??null,release:u.newVersion??null,new_value:u.newValue??null,
  pending:u.pendingChecks??false,pending_versions:u.pendingVersions??[],lockfile_update:u.isLockfileUpdate??false,group:u.groupName??null,slug:u.groupSlug??null,branch:u.branchName??null};}
const rows=[];
try {
 for(const scenario of scenarios){
  const used=[];const lookups=[];
  const selected=scenario==='with_dev_ready'?[pm,dev]:[pm];
  for(const original of file.deps){const d=structuredClone(original);d.updates=[];used.push(d);}
  for(const original of selected){
   const dep=used.find(d=>d.depName===original.depName&&d.depType===original.depType);const isPM=dep.depType==='packageManager';const currentVersion=dep.lockedVersion??dep.currentValue;
   const sourceUrl=sources.get(dep.packageName+'@'+currentVersion);if(!sourceUrl)throw Error('missing exact current source');
   const [ma,mi,pa]=dep.currentValue.split('.').map(Number),patch=`${ma}.${mi}.${pa+1}`,minor=`${ma}.${mi+1}.0`,major=`${ma+1}.0.0`;
   let released=[release(dep.currentValue,1000000)],latest=dep.currentValue;
   if(!isPM){released.push(release(patch,age+1),release(major,age));latest=major;}
   else switch(scenario){
    case 'unchanged':break;
    case 'patch_missing':released.push(release(patch,null));latest=patch;break;
    case 'patch_before':released.push(release(patch,age-1));latest=patch;break;
    case 'patch_at':released.push(release(patch,age));latest=patch;break;
    case 'patch_after':released.push(release(patch,age+1));latest=patch;break;
    case 'highest_pending_minor':released.push(release(patch,age),release(minor,age-1),release(major,age));latest=major;break;
    case 'all_nonmajor_pending':released.push(release(patch,age-1),release(minor,null),release(major,age-1));latest=major;break;
    case 'minor_and_pending_major':released.push(release(patch,age),release(minor,age+1),release(major,age-1));latest=major;break;
    case 'current_missing':released=[release(patch,age),release(minor,age),release(major,age)];latest=major;break;
    case 'prerelease_latest':released.push(release(patch,age),release(`${minor}-alpha.1`,age),release(`${major}-beta.1`,age));latest=patch;break;
    case 'latest_tag_lower':released.push(release(patch,age),release(minor,age),release(major,age));latest=patch;break;
    case 'with_dev_ready':released.push(release(patch,age),release(major,age));latest=major;break;
    case 'latest_observed_absent':released.push(release(patch,age),release(minor,age),release(major,age));latest=null;break;
    case 'latest_older_than_current':latest='0.0.0';released.unshift(release(latest,1000000));released.push(release(patch,age),release(minor,age),release(major,age));break;
    case 'deprecated_targets_clean_current':released=[release(dep.currentValue,1000000,false),release(patch,age,true),release(minor,age,false),release(major,age,true)];latest=major;break;
    case 'deprecated_current':released=[release(dep.currentValue,1000000,true),release(patch,age,true),release(minor,age,false),release(major,age,true)];latest=major;break;
    case 'current_absent_deprecated_targets':released=[release(patch,age,true),release(minor,age,false),release(major,age,true)];latest=major;break;
    case 'unstable_targets':released=[release(dep.currentValue,1000000,null,true),release(patch,age,null,false),release(minor,age,null,true),release(major,age,null,false)];latest=major;break;
    case 'unstable_current':released=[release(dep.currentValue,1000000,null,false),release(`${patch}-alpha.1`,age),release(patch,age,null,true),release(minor,age,null,false),release(major,age,null,true)];latest=major;break;
   }
   const actual=applyDatasourceDefaultConfig(mergeChildConfig(manager,{...dep,manager:'npm',packageFile:'package.json'}));actual.versioning??=getDefaultVersioning(actual.datasource);
   const pre=await applyPackageRules(actual,'pre-lookup');const after=await applyPackageRules({...pre,sourceUrl},'source-url');
   memCache.init();active={name:dep.packageName,response:{sourceUrl,releases:released,tags:latest===null?{}:{latest},respectLatest:true}};const before=calls;
   const result=(await lookupUpdates(pre)).unwrapOrThrow();if(calls!==before+1||result.warnings.length||result.skipReason==='internal-error')throw Error('unexpected lookup issue '+dep.depName+':'+scenario);
   dep.updates=result.updates;const effective=[];
   for(const update of result.updates){
    const cfg=await resolveUpdateTypeConfig({...after,...result,...update},update.updateType);
    effective.push({type:update.updateType,age_seconds:calculateMinimumReleaseAgeMs(cfg)/1000,group:cfg.groupName??null,auto:cfg.automerge,platform:cfg.platformAutomerge,mode:cfg.automergeType,range_strategy:resolveRangeStrategy(cfg)});
   }
   lookups.push({name:dep.depName,dep_type:dep.depType,current:dep.currentValue,locked:dep.lockedVersion??null,source_url:sourceUrl,versioning:after.versioning,pre_range_strategy:resolveRangeStrategy(pre),
    final_current:result.currentVersion??null,fixed:result.fixedVersion??null,skip:result.skipReason??null,released,latest,updates:result.updates.map(projection),effective});
  }
  const pkgFile={...file,packageFile:'package.json',deps:used};const packageFiles={npm:[pkgFile]};const flat=await flattenUpdates(full,packageFiles);const branches=await branchifyUpgrades(full,packageFiles);
  if(branches.errors.length||branches.warnings.length)throw Error('branch generation failed');
  const branchRows=[];
  for(const branch of branches.branches){
   const pmUpdates=branch.upgrades.filter(u=>u.depType==='packageManager');let packageManagerPreview=null,toolAge=null;
   if(pmUpdates.length){
    if(pmUpdates.length!==1)throw Error('duplicate packageManager branch members');const [up]=pmUpdates;
    const updated=updateDependency({fileContent:manifest,packageFile:'package.json',upgrade:up});if(updated===null)throw Error('in-memory packageManager preview failed');
    packageManagerPreview=updated;toolAge=calculatePackageManagerMinimumReleaseAgeMs({config:branch,manager:'npm',packageFile:'package.json',upgrades:branch.upgrades});
   }
   branchRows.push({name:branch.branchName,group:branch.groupName??null,slug:branch.groupSlug??null,auto:branch.automerge,platform:branch.platformAutomerge,mode:branch.automergeType,pending:branch.pendingChecks??false,
    members:branch.upgrades.map(projection),minimum_group_size:branch.minimumGroupSize,package_manager_preview:packageManagerPreview,
    lock_paths:pmUpdates.map(u=>u.managerData?.pnpmLockFile??null),pm_release_age_sync:pmUpdates.length?pmUpdates[0].minimumReleaseAgePackageManagerSync??null:null,
    pm_release_age_ms:toolAge});
  }
  rows.push({scenario,lookups,flattened:flat.map(projection),branches:branchRows});
 }
}finally{NpmDatasource.prototype.getReleases=realGet;memCache.reset();}
console.log(JSON.stringify({catalog_count:resolved.packageRules.length,catalog_digest:catalogDigest,raw_rules_text:rawRulesText,declared_runtime:declaredRuntime,configured_runtime:configuredRuntime,
 lock_fallback_runtime:fallbackRuntime,lock_path:file.managerData.pnpmLockFile,package_manager_is_tool:isTool(pm),actual_package_manager:JSON.parse(manifest).packageManager,tool_graph:toolGraph,
 original_pi_manifest_sha256:createHash('sha256').update(manifest).digest('hex'),source_rows:rows,mocked_release_calls:calls}));
"""


def capture(root,public,sources):
    verify(root);raw_source=sources.read_bytes();equal(hashlib.sha256(raw_source).hexdigest(),SOURCES_SHA);source_rows=load(raw_source)['rows']
    inventory=load((ROOT/'fixtures/public-corpus.json').read_bytes());files=read_files(public/PI,inventory[PI]['files'])
    with TemporaryDirectory() as dirname:
        d=Path(dirname)
        for key in ('package.json','pnpm-lock.yaml'):(d/key).write_text(files[key])
        inp=d/'probe.json';inp.write_text(json.dumps(dict(dir=dirname,raw=files['renovate.json5'],manifest=files['package.json'],sourceRows=source_rows,now=NOW,age=AGE,current=CURRENT,scenarios=SCENARIOS)))
        p=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={dirname}','--input-type=module','-e',PROBE],cwd=root,
            env={'PATH':os.environ['PATH'],'TZ':'UTC','LOG_LEVEL':'fatal','RENOVATE_X_IGNORE_RE2':'true','PM_STAGE_INPUT':str(inp)},capture_output=True,check=True,timeout=180)
    result=load(p.stdout);equal(result['catalog_count'],796);equal(result['catalog_digest'],PROFILES[PI]['catalog_sha256']);equal(digest(result['raw_rules_text']),result['catalog_digest']);equal(result['original_pi_manifest_sha256'],digest(files['package.json']))
    equal(result['mocked_release_calls'],len(SCENARIOS)+1);equal([r['scenario'] for r in result['source_rows']],list(SCENARIOS));validate(result,files['package.json'])
    result.update(revision=REVISION,source_only=True,native_checked=False,synthetic_release_catalog=True,actual_runtime_execution_verified=False,artifact_complete=False,executable=False,
        basis=dict(config_sha256=digest(files['renovate.json5']),manifest_sha256=digest(files['package.json']),lock_sha256=digest(files['pnpm-lock.yaml']),source_sha256=SOURCES_SHA))
    return result


def validate(r,manifest):
    equal([r['declared_runtime'],r['configured_runtime'],r['lock_fallback_runtime'],r['actual_package_manager'],r['package_manager_is_tool'],r['lock_path']],
          [CURRENT,CURRENT,'>=9','pnpm@'+CURRENT,True,'pnpm-lock.yaml'])
    equal(r['tool_graph'],dict(documents=2,tool_lock_file_version='9.0',project_lock_file_version='9.0',tool_specifier=CURRENT,tool_version=CURRENT,tool_package_records=17,tool_snapshot_records=17,
        tool_platform_dependencies=16,project_has_tool_importer=False,last_document_extracted_lock_version=9,pm_locked_version=None))
    patch=('patch','non-major','12.26.1');minor=('minor','non-major','12.27.0');major=('major','major','13.0.0')
    expected={'unchanged':[], 'patch_missing':[(patch,True,[])], 'patch_before':[(patch,True,[])], 'patch_at':[(patch,False,[])], 'patch_after':[(patch,False,[])],
      'highest_pending_minor':[(patch,False,['12.27.0']),(major,False,[])], 'all_nonmajor_pending':[(minor,True,[]),(major,True,[])],
      'minor_and_pending_major':[(minor,False,[]),(major,True,[])], 'current_missing':[(minor,False,[]),(major,False,[])], 'prerelease_latest':[(patch,False,[])],
      'latest_tag_lower':[(patch,False,[])], 'with_dev_ready':[(patch,False,[]),(major,False,[])],
      'latest_observed_absent':[(minor,False,[]),(major,False,[])], 'latest_older_than_current':[(minor,False,[]),(major,False,[])],
      'deprecated_targets_clean_current':[(minor,False,[])], 'deprecated_current':[(minor,False,[]),(major,False,[])],
      'current_absent_deprecated_targets':[(minor,False,[]),(major,False,[])], 'unstable_targets':[(minor,False,[])], 'unstable_current':[(patch,False,[]),(major,False,[])]}
    total_lookup=total_flat=total_branches=pm_branches=0
    for scenario in r['source_rows']:
        sid=scenario['scenario'];pm=next(l for l in scenario['lookups'] if l['dep_type']=='packageManager')
        equal([pm['name'],pm['current'],pm['locked'],pm['source_url'],pm['versioning'],pm['pre_range_strategy'],pm['final_current'],pm['fixed'],pm['skip']],
            ['pnpm',CURRENT,None,'https://github.com/pnpm/pnpm','npm','update-lockfile',CURRENT,CURRENT,None])
        if sid in ('current_missing','current_absent_deprecated_targets'):require(CURRENT not in {r['version'] for r in pm['released']})
        selected=expected[sid];equal(len(pm['updates']),len(selected));equal(len(pm['effective']),len(selected))
        flat=[u for u in scenario['flattened'] if u['dep_type']=='packageManager'];equal(len(flat),len(selected));branch=[b for b in scenario['branches'] if b['package_manager_preview'] is not None];equal(len(branch),len(selected))
        for u,policy,f,b,((kind,bucket,target),pending,alternatives) in zip(pm['updates'],pm['effective'],flat,branch,selected,strict=True):
            expected_value=[kind,bucket,target,target,pending,alternatives,False]
            for row in (u,f,b['members'][0]):equal([row['type'],row['bucket'],row['release'],row['new_value'],row['pending'],row['pending_versions'],row['lockfile_update']],expected_value)
            equal(policy,dict(type=kind,age_seconds=AGE,group=None,auto=True,platform=False,mode='pr',range_strategy='update-lockfile'))
            branch_name=f'renovate/pnpm-{target.split(".")[0]}.x';equal([f['branch'],f['group'],f['slug']],[branch_name,None,None]);equal([b['name'],b['group'],b['slug'],b['pending'],b['auto'],b['platform'],b['mode'],b['minimum_group_size']],
                [branch_name,None,None,pending,True,False,'pr',1]);equal(len(b['members']),1);equal([b['lock_paths'],b['pm_release_age_sync'],b['pm_release_age_ms']],[['pnpm-lock.yaml'],False,None])
            require(manifest.count('"pnpm@'+CURRENT+'"')==1);equal(b['package_manager_preview'],manifest.replace('"pnpm@'+CURRENT+'"','"pnpm@'+target+'"'))
        maintenance=[b for b in scenario['branches'] if b['name']=='renovate/lock-file-maintenance'];equal(len(maintenance),1);equal(maintenance[0]['members'][0]['type'],'lockFileMaintenance');require(maintenance[0]['package_manager_preview'] is None)
        others=[b for b in scenario['branches'] if b not in branch and b not in maintenance]
        if sid=='with_dev_ready':
            equal([(b['name'],b['members'][0]['name'],b['members'][0]['dep_type']) for b in others],[('renovate/npm-non-major-development-dependencies','oxlint','devDependencies'),('renovate/major-oxlint-monorepo','oxlint','devDependencies')]);require(all(len(b['members'])==1 for b in others))
        else:equal(others,[])
        total_lookup+=sum(len(l['updates']) for l in scenario['lookups']);total_flat+=len(scenario['flattened']);total_branches+=len(scenario['branches']);pm_branches+=len(branch)
    equal([total_lookup,total_flat,total_branches,pm_branches],[30,49,49,28])


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('public',type=Path);p.add_argument('--sources',type=Path,default=ROOT/'fixtures/best-practices-audit/public-npm-current-sources.reference.json');p.add_argument('--show-rows',action='store_true');a=p.parse_args()
    try:
        r=capture(a.root,a.public,a.sources)
        if not a.show_rows:
            rows=r.pop('source_rows');r.pop('raw_rules_text');r.update(scenarios=len(rows),source_lookup_proposals=sum(len(l['updates']) for s in rows for l in s['lookups']),source_branches=sum(len(s['branches']) for s in rows),source_package_manager_branches=sum(b['package_manager_preview'] is not None for s in rows for b in s['branches']))
        print(json.dumps(r,sort_keys=True))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):sys.exit('fixed Pi packageManager candidate scope source comparison failed')

if __name__=='__main__':main()
