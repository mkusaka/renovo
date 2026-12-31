"""Whole original public extraction and joint source branch planning; finite, read-only."""
import argparse
import hashlib
from functools import cmp_to_key
from collections import Counter
import json
import os
import re
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from best_practices_composite_oracle import PROFILES,ROOT,SOURCES_SHA,digest
from best_practices_oracle import ESLINT,PI,WORKFLOW,equal
from compare import REVISION,load,require
from groups_oracle import verify
from public_corpus import read_files
from public_pi_digest import ACTIONS

NOW=1798761600
SCENARIOS=('current_only','all_ready','mixed_ready_pending','all_pending','latest_deprecation')
# Actual pinned-source metrics, not generated from the native implementation.
EXPECTED_DROPS={ESLINT:((0,0),(2,0),(2,5),(2,0),(1,0)),PI:((0,0),(3,0),(3,2),(3,0),(3,0))}
EXPECTED_ORDINARY={ESLINT:((11,2,11),(31,14,29),(31,14,24),(31,14,29),(15,3,14)),PI:((3,1,3),(12,6,12),(12,6,11),(12,6,12),(8,2,8))}
EXPECTED={ESLINT:((12,3,12,2),(32,15,30,14),(32,15,25,14),(32,15,30,14),(16,4,15,3)),PI:((4,2,4,1),(24,13,21,8),(25,14,20,9),(25,14,22,9),(19,8,16,3))}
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
import {extractPackageFile as extractActions} from './lib/modules/manager/github-actions/extract.ts';
import {extractPackageFile as extractRegex} from './lib/modules/manager/custom/regex/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {getDatasourceFor,getDefaultVersioning} from './lib/modules/datasource/common.ts';
import {NpmDatasource} from './lib/modules/datasource/npm/index.ts';
import {NodeVersionDatasource} from './lib/modules/datasource/node-version/index.ts';
import {getDependency as npmGetDependency} from './lib/modules/datasource/npm/get.ts';
import {addMetaData} from './lib/modules/datasource/metadata.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {fetchUpdates} from './lib/workers/repository/process/fetch.ts';
import {resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {calculateMinimumReleaseAgeMs,checkMinimumReleaseAge} from './lib/util/minimum-release-age.ts';
import {updateDependency} from './lib/modules/manager/npm/update/dependency/index.ts';
import {getNodeUpdate} from './lib/modules/manager/npm/post-update/node-version.ts';
import {flattenUpdates} from './lib/workers/repository/updates/flatten.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';
import * as memCache from './lib/util/cache/memory/index.ts';
const {project,dir,raw,manifest,workflow,workflowPath,sourceRows,actions,now,scenarios}=JSON.parse(readFileSync(process.env.FULL_LIFECYCLE_INPUT,'utf8'));
GlobalConfig.set({localDir:dir});Settings.defaultZone='utc';Settings.now=()=>now*1000;mock.timers.enable({apis:['Date'],now:now*1000});
const original=json5.parse(raw);const {config:resolved}=await resolveConfigPresets(original);const full=mergeChildConfig({...getConfig(),semanticCommits:'disabled',baseBranch:'main',errors:[],warnings:[]},resolved);
const canonical=x=>Array.isArray(x)?x.map(canonical):x&&typeof x==='object'?Object.fromEntries(Object.keys(x).sort().map(k=>[k,canonical(x[k])])):x;
const rules=JSON.stringify(canonical(resolved.packageRules));const catalogDigest=createHash('sha256').update(rules).digest('hex');
const npmManager=getManagerConfig(full,'npm');const [npmFile]=await extractAllPackageFiles(npmManager,['package.json']);for(const d of npmFile.deps)normalizeDepNames(d);
const ordinary=npmFile.deps.filter(d=>['dependencies','devDependencies'].includes(d.depType));
const npmCurrent=new Map(ordinary.map(d=>[d.packageName,d.lockedVersion??d.currentValue]));for(const d of npmFile.deps.filter(d=>d.depType==='packageManager'))npmCurrent.set(d.packageName,d.currentValue);
const sourceByIdentity=new Map();
for(const row of sourceRows){
 if(row.status!=='observed')continue;
 const endpoint='https://example.invalid/';const metadata=await npmGetDependency({getJson:async(url,opts,schema)=>{
  if(!url.startsWith(endpoint)||decodeURIComponent(url.slice(endpoint.length))!==row.name)throw Error('unexpected metadata identity');
  return {body:schema.parse({name:row.name,versions:{[row.version]:row.source_fields},'dist-tags':{latest:row.version}}),headers:{'cache-control':'public'}};
 }},endpoint,row.name);
 if(!metadata||metadata.releases.length!==1||metadata.releases[0].version!==row.version)throw Error('actual exact metadata identity drift');
 addMetaData(metadata,'npm',row.name);sourceByIdentity.set(row.name+'@'+row.version,metadata.sourceUrl??null);
}
let actionFile=null,regexMatches=0;
if(workflow!==null){
 actionFile=await extractActions(workflow,workflowPath,getManagerConfig(full,'github-actions'));
 for(const d of actionFile.deps){normalizeDepNames(d);if(d.depType==='github-runner'){if(d.depName!=='ubuntu'||d.packageName!=='ubuntu'||d.datasource!=='github-runners'||d.currentValue!=='latest'||d.skipReason!=='invalid-version')throw Error('original runner skip drift '+JSON.stringify(d));continue;}if(d.depType==='uses-with'){if(d.depName!=='node'||d.packageName!=='actions/node-versions'||d.datasource!=='github-releases'||d.currentValue!==undefined||d.skipReason!=='unspecified-version'||d.skipStage!=='extract'||d.versioning!=='node')throw Error('original setup-node input skip drift '+JSON.stringify(d));continue;}if(d.depType!=='action'||d.datasource!=='github-tags'||d.skipReason||d.digestManagedExternally||!actions[d.depName]||d.packageName!==d.depName||d.currentValue!==actions[d.depName][0]||d.currentDigest!==actions[d.depName][1])throw Error('original action inventory drift '+JSON.stringify(d))}
 if(actionFile.deps.filter(d=>d.depType==='action').length!==Object.keys(actions).length||actionFile.deps.filter(d=>d.depType==='github-runner').length!==1||actionFile.deps.filter(d=>d.depType==='uses-with').length!==1)throw Error('missing original action/skip');
 const custom=resolved.customManagers.at(-1);if(!custom||JSON.stringify(custom.matchStrings)!==JSON.stringify(original.customManagers[0].matchStrings))throw Error('original custom manager drift');regexMatches=(await extractRegex(workflow,workflowPath,custom))?.deps.length??0;if(regexMatches)throw Error('original custom regex inventory changed');
}
function lane(dep){if(dep.depType==='packageManager')return 'package_manager';if(['peerDependencies','engines'].includes(dep.depType))return 'peer_engine';if(dep.depType==='action'||dep.depType==='github-runner'||dep.depType==='uses-with')return 'actions';if(['dependencies','devDependencies'].includes(dep.depType))return 'ordinary';throw Error('unsupported original extracted type '+dep.depType)}
function identity(dep,manager,file){return {manager,file,dep_type:dep.depType,name:dep.depName,package_name:dep.packageName,current_value:dep.currentValue??null,locked:dep.lockedVersion??null,current_digest:dep.currentDigest??null,datasource:dep.datasource,lane:lane(dep),extraction_skip:dep.skipReason??null,extraction_skip_stage:dep.skipStage??null}}
const inventory=[...npmFile.deps.map(d=>identity(d,'npm','package.json')),...(actionFile?.deps??[]).map(d=>identity(d,'github-actions',workflowPath))];
for(const d of [...npmFile.deps,...(actionFile?.deps??[])])if((d.skipReason&&!(d.depType==='github-runner'&&d.skipReason==='invalid-version')&&!(d.depType==='uses-with'&&d.skipReason==='unspecified-version'))||(d.depName!==d.packageName&&d.depType!=='uses-with'))throw Error('unreviewed actual extraction '+d.depName);
const expected=project==='eslint-plugin-with-tsc-error'?17:13;if(inventory.length!==expected)throw Error('original inventory drift '+inventory.length);
const tagSource=getDatasourceFor('github-tags'),runnerSource=getDatasourceFor('github-runners'),inputSource=getDatasourceFor('github-releases');const runnerOrig=runnerSource.getReleases,inputOrig=inputSource.getReleases;const npmOrig=NpmDatasource.prototype.getReleases,nodeOrig=NodeVersionDatasource.prototype.getReleases,tagOrig=tagSource.getReleases,digestOrig=tagSource.getDigest;
let catalogs=new Map(),calls=0,digestCalls=0,runnerCalls=0,inputCalls=0,callsByKey=new Map();
const mockRelease=(datasource)=>async function(config){const key=datasource+'|'+config.packageName;const response=catalogs.get(key);if(!response)throw Error('unexpected datasource lookup '+datasource+' '+config.packageName);calls++;callsByKey.set(key,(callsByKey.get(key)??0)+1);return structuredClone(response);};
NpmDatasource.prototype.getReleases=mockRelease('npm');NodeVersionDatasource.prototype.getReleases=mockRelease('node-version');tagSource.getReleases=mockRelease('github-tags');tagSource.getDigest=async function(){digestCalls++;throw Error('digest claim not supplied by synthetic release row');};runnerSource.getReleases=async function(){runnerCalls++;throw Error('original ubuntu-latest must remain an extraction skip before lookup');};inputSource.getReleases=async function(){inputCalls++;throw Error('original setup-node unspecified version must remain an extraction skip before lookup');};
const ts=seconds=>seconds===null?{}:{releaseTimestamp:new Date((now-seconds)*1000).toISOString()};
const rel=(version,seconds,deprecated=null,stable=null)=>({version,...ts(seconds),...(deprecated===null?{}:{isDeprecated:deprecated}),...(stable===null?{}:{isStable:stable})});
const sha=(scenario,name,tag)=>createHash('sha1').update('synthetic-claim:'+scenario+':'+name+':'+tag).digest('hex');
const tagRel=(version,digest,seconds)=>({version,gitRef:version,newDigest:digest,...ts(seconds)});
const sourceCatalog=(name,current,scenario,index)=>{
 const sourceUrl=sourceByIdentity.get(name+'@'+current);if(!sourceUrl)throw Error('exact original source missing '+name+' '+current);
 const [ma,mi,pa]=current.split('.').map(Number);if(![ma,mi,pa].every(Number.isSafeInteger))throw Error('unsupported original current');
 const patch=`${ma}.${mi}.${pa+1}`,minor=`${ma}.${mi+1}.0`,major=`${ma+1}.0.0`;
 let releases=[rel(current,1000000)],latest=current;
 if(scenario==='all_ready'){releases.push(rel(patch,1000000),rel(minor,1000000),rel(major,1000000));latest=major;}
 if(scenario==='mixed_ready_pending'){releases.push(rel(patch,index%2===0?1000000:1),rel(minor,index%3===0?1000000:1),rel(major,index%2===0?1:1000000));latest=major;}
 if(scenario==='all_pending'){releases.push(rel(patch,1),rel(minor,null),rel(major,1));latest=major;}
 if(scenario==='latest_deprecation'){releases=[rel(current,1000000,false),rel(patch,1000000,false),rel(minor,1000000,true),rel(major,1000000,false)];latest=patch;}
 return {sourceUrl,releases,tags:{latest},respectLatest:true};
};
function makeCatalogs(scenario){
 catalogs=new Map();for(const [index,[name,current]] of [...npmCurrent.entries()].entries())catalogs.set('npm|'+name,sourceCatalog(name,current,scenario,index));
 if(actionFile){
  for(const [index,d] of actionFile.deps.filter(d=>d.depType==='action').entries()){
   const [ma,mi,pa]=d.currentValue.slice(1).split('.').map(Number);const patch=`v${ma}.${mi}.${pa+1}`,minor=`v${ma}.${mi+1}.0`,major=`v${ma+1}.0.0`;
   const old=d.currentDigest;let releases=[tagRel(d.currentValue,scenario==='current_only'?old:sha(scenario,d.depName,d.currentValue),scenario==='all_pending'||scenario==='mixed_ready_pending'&&index===0?1:1000000)];
   if(scenario!=='current_only')releases.push(tagRel(patch,sha(scenario,d.depName,patch),scenario==='all_pending'||scenario==='mixed_ready_pending'&&index===1?1:1000000),tagRel(minor,sha(scenario,d.depName,minor),scenario==='all_pending'||scenario==='mixed_ready_pending'&&index!==0?1:1000000),tagRel(major,sha(scenario,d.depName,major),scenario==='all_pending'?1:1000000));
   catalogs.set('github-tags|'+d.packageName,{sourceUrl:tagSource.getSourceUrl(d.packageName),registryUrl:'https://github.com',releases});
  }
  const releases=scenario==='current_only'?[rel('v22.18.0',1000000,null,true)]:scenario==='mixed_ready_pending'||scenario==='all_pending'?[rel('v26.0.0',1000000,null,false),rel('v26.1.0-alpha.1',scenario==='all_pending'?1:1000000,null,false)]:[rel('v22.18.0',1000000,null,true),rel('v26.0.0',1000000,null,true)];
  catalogs.set('node-version|node',{sourceUrl:'https://github.com/nodejs/node',releases});
 }
}
const update=(u)=>({manager:u.manager??null,file:u.packageFile??null,dep_type:u.depType??null,name:u.depName??null,type:u.updateType,bucket:u.bucket??null,current_value:u.currentValue??null,current_version:u.currentVersion??null,current_digest:u.currentDigest??null,release:u.newVersion??null,value:u.newValue??null,digest:u.newDigest??null,pending:u.pendingChecks??false,pending_versions:u.pendingVersions??[],lockfile_update:u.isLockfileUpdate??false,source_is_bump:u.isBump??false});
const flattened=(u)=>({...update(u),source_branch_name:u.branchName,source_group_name:u.groupName??null,source_group_slug:u.groupSlug??null,source_file_replace_position:u.fileReplacePosition??null,source_automerge:u.automerge,source_platform_automerge:u.platformAutomerge,source_automerge_type:u.automergeType,source_minimum_group_size:u.minimumGroupSize});
const branch=(b)=>({name:b.branchName,group:b.groupName??null,slug:b.groupSlug??null,auto:b.automerge,platform:b.platformAutomerge,mode:b.automergeType,minimum_group_size:b.minimumGroupSize,pending:b.pendingChecks??false,members:b.upgrades.map(update),node_runtime_constraint:getNodeUpdate(b.upgrades)??null});
const packageFiles=(npm,actions)=>({npm:[{...npmFile,packageFile:'package.json',deps:npm}],...(actionFile?{'github-actions':[{...actionFile,packageFile:workflowPath,deps:actions}]}:{})});
async function plan(npm,actions){const packages=packageFiles(npm,actions);const flat=await flattenUpdates(full,structuredClone(packages));const out=await branchifyUpgrades(full,structuredClone(packages));if(out.errors.length||out.warnings.length)throw Error('source branchify failure '+JSON.stringify([out.errors,out.warnings]));return {flat:flat.map(flattened),branches:out.branches.map(branch),rawBranches:out.branches};}
const reports=[];
try{
 for(const scenario of scenarios){
  makeCatalogs(scenario);callsByKey=new Map();memCache.init();const lookups=[];const packages=structuredClone(packageFiles(npmFile.deps,actionFile?.deps??[]));
  // Actual worker fetch applies original extraction skip, ignore/enable/profile
  // gates and invokes source lookupUpdates. Datasources above are all bound.
  await fetchUpdates(full,packages);
  const npm=packages.npm[0].deps,actions=packages['github-actions']?.[0]?.deps??[];
  for(const [manager,file,deps,used] of [['npm','package.json',npmFile.deps,npm],...(actionFile?[['github-actions',workflowPath,actionFile.deps,actions]]:[])]){
   const opts=getManagerConfig(full,manager);
   for(const [index,originalDep] of deps.entries()){
    const dep=used[index];const id=identity(originalDep,manager,file);if(dep.depName!==id.name||dep.depType!==id.dep_type)throw Error('fetch identity drift');
    if(id.extraction_skip){if(dep.skipReason!==id.extraction_skip||dep.updates.length)throw Error('source extraction skip changed');lookups.push({...id,source_url:null,response_sha256:null,now,versioning:null,range_strategy:null,source_current:null,skip:dep.skipReason,fixed:null,updates:[],effective:[],lookup_eligible:false});continue;}
    const response=catalogs.get(dep.datasource+'|'+dep.packageName);if(!response)throw Error('missing bound response');
    const actual=applyDatasourceDefaultConfig(mergeChildConfig(opts,{...originalDep,manager,packageFile:file}));actual.versioning??=getDefaultVersioning(actual.datasource);
    const pre=await applyPackageRules(actual,'pre-lookup');const post=await applyPackageRules({...pre,sourceUrl:response.sourceUrl},'source-url');
    if((dep.warnings??[]).length||dep.skipReason==='internal-error'||dep.lookupFailed)throw Error('source lookup failed '+id.name+' '+JSON.stringify([dep.skipReason,dep.warnings]));
    const effective=[];for(const u of dep.updates){const c=await resolveUpdateTypeConfig({...post,...dep,...u},u.updateType);let lookupAge=null,lookupPending=null;
      if(id.lane==='ordinary'){
        if(u.updateType==='pin'){lookupAge=0;lookupPending=false;}
        else {const release=response.releases.find(r=>r.version===u.newVersion);if(!release)throw Error('source selected release missing '+id.name);const lookupConfig=mergeChildConfig({...post,currentVersion:dep.currentVersion},release);const lookupEffective=await resolveUpdateTypeConfig(lookupConfig,u.updateType);const check=checkMinimumReleaseAge(lookupEffective,release.releaseTimestamp);lookupAge=check.minimumReleaseAgeMs/1000;lookupPending=check.isPending;}
      }
      effective.push({type:u.updateType,age_seconds:calculateMinimumReleaseAgeMs(c)/1000,lookup_age_seconds:lookupAge,lookup_pending:lookupPending,source_is_bump:u.isBump??false,group:c.groupName??null,auto:c.automerge,platform:c.platformAutomerge,mode:c.automergeType,range_strategy:resolveRangeStrategy(c)});}
    const responseDigest=createHash('sha256').update(JSON.stringify(canonical(response))).digest('hex');
    lookups.push({...id,source_url:response.sourceUrl,response_sha256:responseDigest,now,versioning:post.versioning,range_strategy:resolveRangeStrategy(post),source_current:dep.currentVersion??null,skip:dep.skipReason??null,fixed:dep.fixedVersion??null,updates:dep.updates.map(update),effective,lookup_eligible:true});
   }
  }
  const {rawBranches,...joint}=await plan(npm,actions);
  // Re-run each independently selected lane with the identical lookup
  // results. Only proposal subsets differ; source catalog and time do not.
  const isolated={};for(const wanted of ['ordinary','package_manager','peer_engine','actions']){if(!lookups.some(l=>l.lane===wanted))continue;const {rawBranches:_raw,...lanePlan}=await plan(npm.map(d=>lane(d)===wanted?d:{...d,updates:[]}),actions.map(d=>lane(d)===wanted?d:{...d,updates:[]}));isolated[wanted]=lanePlan;}
  const previews=[];for(const b of joint.branches){
    const actual=rawBranches.find(x=>x.branchName===b.name);if(!actual)throw Error('actual branch identity drift');
    const members=actual.upgrades.filter(u=>u.manager==='npm'&&u.updateType!=='lockFileMaintenance');let text=manifest;const noEdit=[];
    for(const u of members){const next=updateDependency({fileContent:text,packageFile:'package.json',upgrade:u});if(next===null)throw Error('source in-memory edit failed '+u.depName+' '+u.updateType);if(next===text)noEdit.push([u.depType,u.depName,u.updateType]);text=next;}
    previews.push({branch:b.name,npm_members:members.length,manifest_preview_sha256:createHash('sha256').update(text).digest('hex'),manifest_changed:text!==manifest,no_edit_members:noEdit});
  }
  reports.push({scenario,now,lookups,mocked_response_calls:[...callsByKey.entries()].map(([key,count])=>({key,count})),response_catalogs:[...catalogs.entries()].map(([key,response])=>({key,response,sha256:createHash('sha256').update(JSON.stringify(canonical(response))).digest('hex')})),joint,isolated,previews});
 }
}finally{NpmDatasource.prototype.getReleases=npmOrig;NodeVersionDatasource.prototype.getReleases=nodeOrig;tagSource.getReleases=tagOrig;tagSource.getDigest=digestOrig;runnerSource.getReleases=runnerOrig;inputSource.getReleases=inputOrig;memCache.reset();}
console.log(JSON.stringify({catalog_count:resolved.packageRules.length,catalog_digest:catalogDigest,raw_rules_text:rules,inventory,actual_custom_regex_matches:regexMatches,mocked_release_calls:calls,unbound_digest_calls:digestCalls,unexpected_runner_lookup_calls:runnerCalls,unexpected_setup_node_lookup_calls:inputCalls,reports}));
"""


def capture(root,public,sources):
    verify(root);source_bytes=sources.read_bytes();equal(hashlib.sha256(source_bytes).hexdigest(),SOURCES_SHA);source_rows=load(source_bytes)['rows'];inv=load((ROOT/'fixtures/public-corpus.json').read_bytes());results={}
    for project,profile in PROFILES.items():
        files=read_files(public/project,inv[project]['files']);lock=profile['lock']
        with TemporaryDirectory() as dirname:
            d=Path(dirname)
            for key in ('package.json',lock):(d/key).write_text(files[key])
            inp=d/'probe.json';inp.write_text(json.dumps(dict(project=project,dir=dirname,raw=files['renovate.json5'],manifest=files['package.json'],workflow=files.get(WORKFLOW),workflowPath=WORKFLOW,sourceRows=source_rows,actions=ACTIONS if project==PI else {},now=NOW,scenarios=SCENARIOS)))
            p=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={dirname}','--input-type=module','-e',PROBE],cwd=root,env={'PATH':os.environ['PATH'],'TZ':'UTC','LOG_LEVEL':'fatal','RENOVATE_X_IGNORE_RE2':'true','FULL_LIFECYCLE_INPUT':str(inp)},capture_output=True,check=False,timeout=180)
            if p.returncode:raise ValueError(f'{project}: source process failed {p.stderr.decode(errors="replace")[-2000:]}')
        result=load(p.stdout);expected_count=793 if project==ESLINT else 796;equal(result['catalog_count'],expected_count);equal(result['catalog_digest'],profile['catalog_sha256']);equal(digest(result['raw_rules_text']),result['catalog_digest']);result['basis']=dict(config_sha256=digest(files['renovate.json5']),manifest_sha256=digest(files['package.json']),lock_sha256=digest(files[lock]),workflow_sha256=None if WORKFLOW not in files else digest(files[WORKFLOW]),source_sha256=SOURCES_SHA);results[project]=result;validate(project,result,files['package.json'])
    return dict(revision=REVISION,source_only=True,native_checked=False,synthetic_release_catalog=True,actual_registry_or_runtime_verified=False,artifact_complete=False,executable=False,results=results)


def member_key(u):return tuple(u[k] for k in ('manager','file','dep_type','name','type','release','value','digest'))


def source_member_order(a,b):
    # Exact finite source generateBranchConfig ordering for this fixture's
    # non-types-special branch. Position-bearing entries go last, highest
    # offset first; otherwise UTF-16 lexical depName order (all actual ASCII).
    pa,pb=a['source_file_replace_position'],b['source_file_replace_position']
    if pa and pb:return -1 if pa>pb else 1
    if pa:return 1
    if pb:return -1
    if a['name'] is None or b['name'] is None:return 0
    return (a['name']>b['name'])-(a['name']<b['name'])


def replay_source_branch_membership(plan):
    by_name={}
    for u in plan['flat']:
        require(isinstance(u['source_branch_name'],str));by_name.setdefault(u['source_branch_name'],[]).append(u)
    equal(list(by_name),[b['name'] for b in plan['branches']]);dropped=[]
    for branch in plan['branches']:
        name=branch['name'];rows=by_name[name];seen={};kept=[]
        # Source branchify reverses its initial unshifted collection back
        # into flattened order before collision checking. Later differing
        # truthy values for the same file/name/current are ignored.
        for u in rows:
            identity=(u['file'],u['name'],u['current_value']);previous=seen.get(identity)
            if previous is not None and previous['value'] and previous['value']!=u['value']:
                dropped.append(dict(branch=name,reason='first_declaration_value_collision',winner=list(member_key(previous)),discard=list(member_key(u))));continue
            seen[identity]=u;kept.append(u)
        require(kept)
        if any(not u['pending'] for u in kept):
            for u in kept:
                if u['pending']:dropped.append(dict(branch=name,reason='pending_member_in_ready_branch',winner=None,discard=list(member_key(u))))
            kept=[u for u in kept if not u['pending']]
        # Source reverses retained members again before generateBranchConfig.
        ordered=sorted(reversed(kept),key=cmp_to_key(source_member_order));require(ordered)
        require(len(ordered)==1 or all(u['source_group_name'] is not None for u in ordered))
        equal([list(member_key(u)) for u in ordered],[list(member_key(u)) for u in branch['members']]);first=ordered[0]
        group_eligible=len({u['name'] for u in ordered})>1 or len({u['release'] for u in ordered})>1
        equal([branch['group'],branch['slug'],branch['pending'],branch['auto'],branch['platform'],branch['mode'],branch['minimum_group_size']],[first['source_group_name'] if group_eligible else None,first['source_group_slug'],all(u['pending'] for u in ordered),all(u['source_automerge'] for u in ordered),first['source_platform_automerge'],first['source_automerge_type'],first['source_minimum_group_size']])
    return dropped


def replay_ordinary_manifest_previews(result,manifest):
    # Independent finite source-byte expectation, not a generic editor. The
    # original manifest hash was checked. Match each exact member key+old
    # literal uniquely, replace only its literal, and independently require
    # semantic changes to the member's original section and key.
    equal(digest(manifest),result['basis']['manifest_sha256']);checked=changed=0
    for case in result['reports']:
        previews={p['branch']:p for p in case['previews']}
        for branch in case['isolated']['ordinary']['branches']:
            if branch['name']=='renovate/lock-file-maintenance':continue
            text=manifest;expected=json.loads(manifest)
            for member in branch['members']:
                key=json.dumps(member['name']);old=json.dumps(member['current_value']);new=json.dumps(member['value']);matches=list(re.finditer(re.escape(key)+r'\s*:\s*'+re.escape(old),text));equal(len(matches),1)
                match=matches[0];start=match.end()-len(old);text=text[:start]+new+text[match.end():];equal(expected[member['dep_type']][member['name']],member['current_value']);expected[member['dep_type']][member['name']]=member['value'];equal(json.loads(text),expected)
            source=previews[branch['name']];equal(digest(text),source['manifest_preview_sha256']);equal(text!=manifest,source['manifest_changed']);checked+=1;changed+=text!=manifest
    equal(checked,changed);return checked


def validate(project,result,manifest=None):
    inventory=result['inventory'];expected={'ordinary':14,'peer_engine':3} if project==ESLINT else {'ordinary':5,'package_manager':1,'peer_engine':2,'actions':5};equal({k:sum(d['lane']==k for d in inventory) for k in expected},expected);equal(len(inventory),sum(expected.values()));equal(result['actual_custom_regex_matches'],0);equal(result['mocked_release_calls'],sum(r['count'] for c in result['reports'] for r in c['mocked_response_calls']));equal(result['unbound_digest_calls'],0);equal(result['unexpected_runner_lookup_calls'],0);equal(result['unexpected_setup_node_lookup_calls'],0);equal(result['mocked_release_calls'],70 if project==ESLINT else 50);equal([x['scenario'] for x in result['reports']],list(SCENARIOS))
    ids={(d['manager'],d['file'],d['dep_type'],d['name']) for d in inventory};equal(len(ids),len(inventory));bumps=0
    for case,metrics,drop_counts,ordinary_counts in zip(result['reports'],EXPECTED[project],EXPECTED_DROPS[project],EXPECTED_ORDINARY[project],strict=True):
        equal(case['now'],NOW);lookups=case['lookups'];require({(d['manager'],d['file'],d['dep_type'],d['name']) for d in lookups}==ids);equal(len(lookups),len(ids));catalogs={r['key']:r for r in case['response_catalogs']};equal(len(catalogs),len(case['response_catalogs']))
        for r in catalogs.values():equal(r['sha256'],digest(json.dumps(r['response'],sort_keys=True,separators=(',',':'),ensure_ascii=False)))
        require({r['key'] for r in case['mocked_response_calls']}==set(catalogs));equal(len(case['mocked_response_calls']),len(catalogs));require(all(r['count']>=1 for r in case['mocked_response_calls']))
        for row in lookups:
            if row['extraction_skip'] is not None:
                expected_skip=['github-runner','ubuntu','ubuntu','github-runners','latest','invalid-version',None] if row['dep_type']=='github-runner' else ['uses-with','node','actions/node-versions','github-releases',None,'unspecified-version','extract'];equal([row['dep_type'],row['name'],row['package_name'],row['datasource'],row['current_value'],row['skip'],row['extraction_skip_stage']],expected_skip);equal([row['extraction_skip'],row['source_url'],row['response_sha256'],row['lookup_eligible'],row['updates']],[row['skip'],None,None,False,[]]);continue
            require(row['lookup_eligible']);source=catalogs[row['datasource']+'|'+row['package_name']];equal(row['response_sha256'],source['sha256']);equal(row['source_url'],source['response']['sourceUrl']);equal(row['now'],NOW);equal(len(row['updates']),len(row['effective']));require(row['skip'] not in ('internal-error',))
            if row['lane']=='ordinary':
                for u,e in zip(row['updates'],row['effective'],strict=True):
                    equal([u['source_is_bump'],u['pending']],[e['source_is_bump'],e['lookup_pending']]);bumps+=e['source_is_bump']
                    if e['source_is_bump']:equal([e['lookup_age_seconds'],e['age_seconds']],[261000,0])
                    else:equal(e['lookup_age_seconds'],e['age_seconds'])
        joint=case['joint'];names=[x['name'] for x in joint['branches']];equal(len(names),len(set(names)));equal(names.count('renovate/lock-file-maintenance'),1);require(set(case['isolated'])==set(expected));flat_keys={member_key(u) for u in joint['flat']};equal(len(flat_keys),len(joint['flat']));members=[member_key(u) for b in joint['branches'] for u in b['members'] if u['type']!='lockFileMaintenance'];equal(len(members),len(set(members)));require(set(members)<=flat_keys)
        # Only source branches are compared; isolated lanes may not be
        # concatenated blindly if the source groups the same branch name.
        isolated={}
        for lane,plan in case['isolated'].items():
            for b in plan['branches']:
                if b['name']=='renovate/lock-file-maintenance':continue
                isolated.setdefault(b['name'],[]).append((lane,b))
        full={b['name']:b for b in joint['branches'] if b['name']!='renovate/lock-file-maintenance'};deltas=[]
        for key in sorted(set(full)|set(isolated)):
            entries=isolated.get(key,[]);entry=full.get(key)
            if len(entries)!=1 or entry!=entries[0][1]:deltas.append(dict(branch=key,lanes=[lane for lane,_ in entries],joint=entry is not None,isolated_count=len(entries)))
        case['isolated_vs_joint_differences']=deltas;case['cross_lane_branch_name_collisions']=[key for key,entries in isolated.items() if len(entries)>1];case['source_branch_membership_drops']=replay_source_branch_membership(joint)
        # Reproduce the observed finite relation, not a general disjointness claim.
        equal(deltas,[]);equal(case['cross_lane_branch_name_collisions'],[]);equal(len(case['source_branch_membership_drops']),len(joint['flat'])-sum(len(b['members']) for b in joint['branches']));drop_types=Counter(d['reason'] for d in case['source_branch_membership_drops']);equal([drop_types['first_declaration_value_collision'],drop_types['pending_member_in_ready_branch']],list(drop_counts))
        ordinary=case['isolated']['ordinary'];ordinary_flat=[u for u in ordinary['flat'] if u['type']!='lockFileMaintenance'];ordinary_branches=[b for b in ordinary['branches'] if b['name']!='renovate/lock-file-maintenance'];equal([len(ordinary_flat),len(ordinary_branches),sum(len(b['members']) for b in ordinary_branches)],list(ordinary_counts));case['ordinary_membership_drops']=replay_source_branch_membership(ordinary);equal(len(case['ordinary_membership_drops']),len(ordinary_flat)-sum(len(b['members']) for b in ordinary_branches))
        equal([len(joint['flat']),len(joint['branches']),sum(len(b['members']) for b in joint['branches']),sum(x['manifest_changed'] for x in case['previews'])],list(metrics));equal(sum(u['lockfile_update'] for u in joint['flat']),0)
        if case['scenario']=='current_only':
            equal(names,['renovate/definitelytyped','renovate/pin-dependencies','renovate/lock-file-maintenance'] if project==ESLINT else ['renovate/pin-dependencies','renovate/lock-file-maintenance']);equal(sum(u['type']=='pin' for u in joint['flat']),11 if project==ESLINT else 3)
        require({x['branch'] for x in case['previews']}==set(names));equal(len(case['previews']),len(names))
        for preview in case['previews']:require(len(preview['manifest_preview_sha256'])==64)
    equal(bumps,12 if project==ESLINT else 0)
    if manifest is not None:equal(replay_ordinary_manifest_previews(result,manifest),47 if project==ESLINT else 21)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('public',type=Path);p.add_argument('--sources',type=Path,default=ROOT/'fixtures/best-practices-audit/public-npm-current-sources.reference.json');p.add_argument('--show-rows',action='store_true');a=p.parse_args()
    try:
        r=capture(a.root,a.public,a.sources)
        if not a.show_rows:
            profiles=r.pop('results');r['profiles']={project:dict(identities=len(x['inventory']),source_lookups=x['mocked_release_calls'],scenarios=len(x['reports']),flattened=sum(len(c['joint']['flat']) for c in x['reports']),joint_branches=sum(len(c['joint']['branches']) for c in x['reports']),joint_members=sum(len(b['members']) for c in x['reports'] for b in c['joint']['branches']),isolated_vs_joint_differences=sum(len(c['isolated_vs_joint_differences']) for c in x['reports']),cross_lane_collisions=sum(len(c['cross_lane_branch_name_collisions']) for c in x['reports']),branch_member_drops=sum(len(c['source_branch_membership_drops']) for c in x['reports'])) for project,x in profiles.items()}
        print(json.dumps(r,sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError) as e:sys.exit(f'original full lifecycle source comparison failed: {e}')

if __name__=='__main__':main()
