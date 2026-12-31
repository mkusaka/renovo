"""Original wildcard peers and Pi Node engine: finite pinned source decisions only."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from best_practices_composite_oracle import PROFILES,ROOT,SOURCES_SHA,digest
from best_practices_oracle import ESLINT,PI,equal
from compare import REVISION,load,require
from groups_oracle import verify
from public_corpus import read_files

NOW=1798761600
START26=1793145600
AGE=606600
PEER_CASES=('base','latest_lower','latest_absent','deprecated_highest','all_deprecated','prerelease_latest','direct_version_absent','only_prerelease')
ENGINE_CASES=('lts_catalog','non_lts_highest','prerelease_next_major','only_below_range','sole_satisfying','same_major_pre_before_lts','same_major_pre_at_lts','same_major_pre_after_lts','current_explicit_unstable','same_major_pending_before_age','same_major_exact_age')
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
import {applyDatasourceFilters} from './lib/modules/datasource/index.ts';
import {NpmDatasource} from './lib/modules/datasource/npm/index.ts';
import {NodeVersionDatasource} from './lib/modules/datasource/node-version/index.ts';
import {getDependency as npmGetDependency} from './lib/modules/datasource/npm/get.ts';
import {addMetaData} from './lib/modules/datasource/metadata.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import * as versioning from './lib/modules/versioning/index.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveCurrentVersion} from './lib/workers/repository/process/lookup/current.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {filterVersions} from './lib/workers/repository/process/lookup/filter.ts';
import {resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {calculateMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {getNodeUpdate} from './lib/modules/manager/npm/post-update/node-version.ts';
import {updateDependency} from './lib/modules/manager/npm/update/dependency/index.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';
import {isTool} from './lib/modules/manager/npm/dep-types.ts';
import * as memCache from './lib/util/cache/memory/index.ts';
const {dir,raw,manifest,sourceRows,now,start26,age,peerCases,engineCases}=JSON.parse(readFileSync(process.env.PEER_ENGINE_INPUT,'utf8'));
GlobalConfig.set({localDir:dir});Settings.defaultZone='utc';Settings.now=()=>now*1000;mock.timers.enable({apis:['Date'],now:now*1000});
const {config:resolved}=await resolveConfigPresets(json5.parse(raw));const full=mergeChildConfig({...getConfig(),semanticCommits:'disabled',warnings:[],errors:[]},resolved);const manager=getManagerConfig(full,'npm');
const canonical=x=>Array.isArray(x)?x.map(canonical):x&&typeof x==='object'?Object.fromEntries(Object.keys(x).sort().map(k=>[k,canonical(x[k])])):x;
const rules=JSON.stringify(canonical(resolved.packageRules));const catalogDigest=createHash('sha256').update(rules).digest('hex');
const [file]=await extractAllPackageFiles(manager,['package.json']);for(const dep of file.deps)normalizeDepNames(dep);
const selected=file.deps.filter(d=>d.depType==='peerDependencies'||d.depType==='engines');
const sources=new Map();
for(const row of sourceRows){
 if(row.status!=='observed')continue;
 const endpoint='https://example.invalid/';const metadata=await npmGetDependency({getJson:async(url,opts,schema)=>{
  if(!url.startsWith(endpoint)||decodeURIComponent(url.slice(endpoint.length))!==row.name)throw Error('unexpected exact metadata request');
  return {body:schema.parse({name:row.name,versions:{[row.version]:row.source_fields},'dist-tags':{latest:row.version}}),headers:{'cache-control':'public'}};
 }},endpoint,row.name);
 if(!metadata||metadata.releases.length!==1||metadata.releases[0].version!==row.version)throw Error('exact current source drift');
 addMetaData(metadata,'npm',row.name);sources.set(row.name+'@'+row.version,metadata.sourceUrl??null);
}
const npmOrig=NpmDatasource.prototype.getReleases,nodeOrig=NodeVersionDatasource.prototype.getReleases;let active=null,calls=0;
NpmDatasource.prototype.getReleases=async function(config){if(!active||active.datasource!=='npm'||active.name!==config.packageName)throw Error('unexpected npm lookup');calls++;return structuredClone(active.response);};
NodeVersionDatasource.prototype.getReleases=async function(config){if(!active||active.datasource!=='node-version'||active.name!==config.packageName)throw Error('unexpected Node lookup');calls++;return structuredClone(active.response);};
function release(version,at,deprecated=null,stable=null,seconds=1000000){return {version,releaseTimestamp:new Date((at-seconds)*1000).toISOString(),...(deprecated===null?{}:{isDeprecated:deprecated}),...(stable===null?{}:{isStable:stable})};}
const projection=r=>({version:r.version,deprecated:r.isDeprecated??null,source_stable:r.isStable??null,published:Math.floor(Date.parse(r.releaseTimestamp)/1000)});
const update=u=>({type:u.updateType,release:u.newVersion??null,value:u.newValue??null,bucket:u.bucket??null,pending:u.pendingChecks??false,pending_versions:u.pendingVersions??[],lockfile_update:u.isLockfileUpdate??false});
const reports=[];
try{
 for(const dep of selected){
  const peer=dep.depType==='peerDependencies';let currentSibling=null,sourceUrl;
  if(peer){
   const direct=file.deps.find(d=>d.depName===dep.depName&&['dependencies','devDependencies'].includes(d.depType));
   if(!direct||dep.currentValue!=='*'||dep.datasource!=='npm')throw Error('wildcard identity drift');
   currentSibling=direct.lockedVersion??direct.currentValue;sourceUrl=sources.get(dep.packageName+'@'+currentSibling);
  }else{
   if(dep.depName!=='node'||dep.datasource!=='node-version'||dep.currentValue!=='>=22.18.0'||!isTool(dep))throw Error('original engine identity drift');
   sourceUrl='https://github.com/nodejs/node';
  }
  if(!sourceUrl||dep.depName!==dep.packageName||dep.skipReason)throw Error('actual peer/engine extraction failure');
  const actual=applyDatasourceDefaultConfig(mergeChildConfig(manager,{...dep,manager:'npm',packageFile:'package.json'}));actual.versioning??=getDefaultVersioning(actual.datasource);
  const pre=await applyPackageRules(actual,'pre-lookup');const post=await applyPackageRules({...pre,sourceUrl},'source-url');const api=versioning.get(pre.versioning);const strategy=resolveRangeStrategy(post);
  const rows=[];
  for(const scenario of peer?peerCases:engineCases){
   let at=now,released,latest=null;
   if(peer){
    const [ma,mi,pa]=currentSibling.split('.').map(Number),patch=`${ma}.${mi}.${pa+1}`,minor=`${ma}.${mi+1}.0`,major=`${ma+1}.0.0`;
    released=[release(currentSibling,at),release(patch,at),release(minor,at),release(major,at)];latest=major;
    switch(scenario){
     case 'latest_lower':latest=patch;break;
     case 'latest_absent':latest=null;break;
     case 'deprecated_highest':released=[release(currentSibling,at,false),release(patch,at,false),release(minor,at,false),release(major,at,true)];break;
     case 'all_deprecated':released=[release(currentSibling,at,true),release(patch,at,true),release(minor,at,true),release(major,at,true)];break;
     case 'prerelease_latest':latest=`${major}-alpha.1`;released=[release(currentSibling,at),release(patch,at),release(latest,at)];break;
     case 'direct_version_absent':released=[release(patch,at),release(minor,at),release(major,at)];break;
     case 'only_prerelease':latest=`${major}-alpha.1`;released=[release(latest,at)];break;
    }
   }else{
    released=[release('v22.18.0',at,null,true),release('v22.20.0',at,null,true),release('v24.0.0',at,null,true),release('v26.0.0',at,null,true)];
    switch(scenario){
     case 'non_lts_highest':released.push(release('v27.0.0',at,null,false));break;
     case 'prerelease_next_major':released.push(release('v27.0.0-alpha.1',at,null,false));break;
     case 'only_below_range':released=[release('v22.17.0',at,null,true),release('v21.0.0',at,null,false)];break;
     case 'sole_satisfying':released=[release('v22.17.0',at,null,true),release('v22.18.0',at,null,true)];break;
     case 'same_major_pre_before_lts':case 'same_major_pre_at_lts':case 'same_major_pre_after_lts':
       at=start26+(scenario==='same_major_pre_before_lts'?-1:scenario==='same_major_pre_after_lts'?1:0);released=[release('v24.0.0',at,null,true),release('v26.0.0',at,null,true),release('v26.1.0-alpha.1',at,null,false)];break;
     case 'current_explicit_unstable':released=[release('v26.0.0',at,null,false),release('v26.1.0-alpha.1',at,null,false)];break;
     case 'same_major_pending_before_age':case 'same_major_exact_age':released=[release('v26.0.0',at,null,false),release('v26.1.0-alpha.1',at,null,false,scenario==='same_major_pending_before_age'?age-1:age)];break;
    }
   }
   Settings.now=()=>at*1000;mock.timers.setTime(at*1000);
   const response={sourceUrl,releases:released,...(peer?{tags:latest===null?{}:{latest},respectLatest:true}:{})};
   const all=applyDatasourceFilters(structuredClone(response),pre).releases.filter(r=>api.isVersion(r.version));const current=resolveCurrentVersion(dep.currentValue,dep.lockedVersion,api,strategy,latest??undefined,all);
   const filtered=current?filterVersions(post,current,latest??undefined,all,api).filter(r=>api.isCompatible(r.version,dep.currentValue)):[];
   memCache.init();active={name:dep.packageName,datasource:dep.datasource,response};const before=calls;const result=(await lookupUpdates(pre)).unwrapOrThrow();
   if(calls!==before+1||result.skipReason==='internal-error')throw Error('unexpected source lookup response '+dep.depName+' '+scenario);
   const updates=[];
   for(const u of result.updates){
    const effective=await resolveUpdateTypeConfig({...post,...result,...u},u.updateType);
    const updated=updateDependency({fileContent:manifest,packageFile:'package.json',upgrade:{...dep,...u}});
    updates.push({...update(u),effective_age_seconds:calculateMinimumReleaseAgeMs(effective)/1000,manifest_preview:updated??null});
   }
   const directValues=filtered.map(r=>({version:r.version,value:api.getNewValue({currentValue:dep.currentValue,currentVersion:current,newVersion:r.version,rangeStrategy:strategy})??null}));
   const branchDeps=file.deps.map(d=>d===dep?{...structuredClone(d),...structuredClone(result),updates:result.updates}:{...structuredClone(d),updates:[]});
   const branches=await branchifyUpgrades(full,{npm:[{...file,packageFile:'package.json',deps:branchDeps}]});
   if(branches.errors.length||branches.warnings.length)throw Error('unexpected branch generation issue');
   const selectedBranches=branches.branches.filter(b=>b.upgrades.some(u=>u.depName===dep.depName&&u.depType===dep.depType)).map(b=>({name:b.branchName,group:b.groupName??null,slug:b.groupSlug??null,pending:b.pendingChecks??false,auto:b.automerge,platform:b.platformAutomerge,mode:b.automergeType,members:b.upgrades.map(update)}));
   rows.push({scenario,now:at,latest,runtime_update_constraint:getNodeUpdate(result.updates.map(u=>({...dep,...u})))??null,raw:released.map(projection),source_filtered:filtered.map(r=>r.version),raw_current:current??null,reported_current:result.currentVersion??null,fixed:result.fixedVersion??null,skip:result.skipReason??null,warnings:result.warnings.length,direct_candidate_values:directValues,updates,branches:selectedBranches,maintenance_proposals:branches.branches.filter(b=>b.branchName==='renovate/lock-file-maintenance').length});
  }
  reports.push({dep_type:dep.depType,name:dep.depName,package_name:dep.packageName,declared:dep.currentValue,locked:dep.lockedVersion??null,datasource:dep.datasource,source_url:sourceUrl,
   exact_sibling_current_metadata:currentSibling,versioning:post.versioning,strategy,source_enabled:post.enabled??null,filter_policy:{respect_latest:post.respectLatest,ignore_deprecated:post.ignoreDeprecated,ignore_unstable:post.ignoreUnstable,max_major_increment:post.maxMajorIncrement,allowed_versions:post.allowedVersions??null,follow_tag:post.followTag??null},tool:isTool(dep),rows});
 }
}finally{NpmDatasource.prototype.getReleases=npmOrig;NodeVersionDatasource.prototype.getReleases=nodeOrig;memCache.reset();}
console.log(JSON.stringify({catalog_count:resolved.packageRules.length,catalog_digest:catalogDigest,raw_rules_text:rules,mocked_lookup_calls:calls,reports}));
"""


def capture(root,public,sources):
    verify(root);source_bytes=sources.read_bytes();equal(hashlib.sha256(source_bytes).hexdigest(),SOURCES_SHA);rows=load(source_bytes)['rows'];inv=load((ROOT/'fixtures/public-corpus.json').read_bytes());results={}
    for project,profile in PROFILES.items():
        files=read_files(public/project,inv[project]['files']);lock=profile['lock']
        with TemporaryDirectory() as dirname:
            d=Path(dirname)
            for key in ('package.json',lock):(d/key).write_text(files[key])
            inp=d/'probe.json';inp.write_text(json.dumps(dict(dir=dirname,raw=files['renovate.json5'],manifest=files['package.json'],sourceRows=rows,now=NOW,start26=START26,age=AGE,peerCases=PEER_CASES,engineCases=ENGINE_CASES)))
            p=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={dirname}','--input-type=module','-e',PROBE],cwd=root,env={'PATH':os.environ['PATH'],'TZ':'UTC','LOG_LEVEL':'fatal','RENOVATE_X_IGNORE_RE2':'true','PEER_ENGINE_INPUT':str(inp)},capture_output=True,check=True,timeout=180)
        result=load(p.stdout);equal(result['catalog_count'],793 if project==ESLINT else 796);equal(result['catalog_digest'],profile['catalog_sha256']);equal(digest(result['raw_rules_text']),result['catalog_digest']);equal(result['mocked_lookup_calls'],sum(len(x['rows']) for x in result['reports']))
        result['basis']=dict(config_sha256=digest(files['renovate.json5']),manifest_sha256=digest(files['package.json']),lock_sha256=digest(files[lock]),source_sha256=SOURCES_SHA);results[project]=result;validate_project(project,result,files['package.json'])
    return dict(revision=REVISION,source_only=True,native_checked=False,synthetic_release_catalog=True,actual_registry_or_runtime_verified=False,artifact_complete=False,executable=False,results=results)


def validate_project(project,result,manifest):
    expected_names={('@typescript-eslint/parser','peerDependencies'),('eslint','peerDependencies'),('typescript','peerDependencies')} if project==ESLINT else {('@earendil-works/pi-coding-agent','peerDependencies'),('node','engines')}
    require({(x['name'],x['dep_type']) for x in result['reports']}==expected_names)
    metrics=[0,0,0,0,0]
    for row in result['reports']:
        peer=row['dep_type']=='peerDependencies';cases=row['rows'];equal(row['locked'],None);require(row['source_enabled'] and row['name']==row['package_name']);equal(row['filter_policy'],dict(respect_latest=True,ignore_deprecated=True,ignore_unstable=True,max_major_increment=500,allowed_versions=None,follow_tag=None))
        if peer:
            current=row['exact_sibling_current_metadata'];ma,mi,pa=map(int,current.split('.'));patch=f'{ma}.{mi}.{pa+1}';minor=f'{ma}.{mi+1}.0';major=f'{ma+1}.0.0'
            equal([row['declared'],row['datasource'],row['versioning'],row['strategy'],row['tool']],['*','npm','npm','bump' if project==ESLINT else 'widen',False])
            expected_current=[current,current,current,current,current,current,patch,None] if project==ESLINT else [major,patch,major,minor,major,patch,major,None]
            expected_filter=[[patch,minor,major],[patch],[patch,minor,major],[patch,minor],[patch,minor,major],[patch],[minor,major],[]] if project==ESLINT else [[] for _ in PEER_CASES]
            equal([c['scenario'] for c in cases],list(PEER_CASES));equal([c['raw_current'] for c in cases],expected_current);equal([c['source_filtered'] for c in cases],expected_filter)
            for c in cases:
                equal(c['direct_candidate_values'],[dict(version=v,value=None) for v in c['source_filtered']]);equal(c['updates'],[]);equal(c['branches'],[])
        else:
            equal([row['declared'],row['datasource'],row['source_url'],row['exact_sibling_current_metadata'],row['versioning'],row['strategy'],row['tool']],['>=22.18.0','node-version','https://github.com/nodejs/node',None,'node','update-lockfile',True]);equal([c['scenario'] for c in cases],list(ENGINE_CASES))
            expected_current=['v26.0.0','v27.0.0','v26.0.0',None,'v22.18.0',*(['v26.0.0']*6)]
            equal([c['raw_current'] for c in cases],expected_current)
            with_update={'same_major_pre_before_lts','same_major_pre_at_lts','current_explicit_unstable','same_major_pending_before_age','same_major_exact_age'}
            for c in cases:
                sid=c['scenario'];candidate='v26.1.0-alpha.1';value='26.1.0-alpha.1';expected=[candidate] if sid in with_update else []
                equal(c['source_filtered'],expected);equal(c['direct_candidate_values'],[dict(version=v,value=value) for v in expected]);equal(len(c['updates']),len(expected));equal(len(c['branches']),len(expected))
                if expected:
                    pending=sid=='same_major_pending_before_age';u=c['updates'][0];branch=c['branches'][0];require(manifest.count('">=22.18.0"')==1)
                    equal(u,dict(type='minor',release=candidate,value=value,bucket='non-major',pending=pending,pending_versions=[],lockfile_update=False,effective_age_seconds=AGE,manifest_preview=manifest.replace('">=22.18.0"','"'+value+'"')))
                    equal(branch,dict(name='renovate/node-26.x',group=None,slug=None,pending=pending,auto=True,platform=False,mode='pr',members=[{k:v for k,v in u.items() if k not in ('effective_age_seconds','manifest_preview')}]))
                if sid in ('same_major_pre_before_lts','same_major_pre_at_lts','same_major_pre_after_lts'):equal(c['now'],START26+(-1 if sid.endswith('before_lts') else 1 if sid.endswith('after_lts') else 0))
        for c in cases:
            equal(c['runtime_update_constraint'],None if peer or not c['updates'] else c['updates'][0]['value']);equal([c['reported_current'],c['fixed'],c['skip'],c['warnings'],c['maintenance_proposals']],[c['raw_current'],None,'invalid-value' if c['raw_current'] is None else None,0,1])
            metrics[0]+=len(c['source_filtered']);metrics[1]+=len(c['updates']);metrics[2]+=len(c['branches']);metrics[3]+=int(c['skip']=='invalid-value');metrics[4]+=c['maintenance_proposals']
    equal(metrics,[45,0,0,3,24] if project==ESLINT else [5,5,5,2,19])


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('public',type=Path);p.add_argument('--sources',type=Path,default=ROOT/'fixtures/best-practices-audit/public-npm-current-sources.reference.json');p.add_argument('--show-rows',action='store_true');a=p.parse_args()
    try:
        r=capture(a.root,a.public,a.sources)
        if not a.show_rows:
            results=r.pop('results');rows=[x for p in results.values() for x in p['reports']];r.update(identities=len(rows),source_lookup_calls=sum(len(x['rows']) for x in rows),source_filtered_candidates=sum(len(c['source_filtered']) for x in rows for c in x['rows']),source_lookup_updates=sum(len(c['updates']) for x in rows for c in x['rows']))
        print(json.dumps(r,sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit('original wildcard peer and Node engine source comparison failed')

if __name__=='__main__':main()
