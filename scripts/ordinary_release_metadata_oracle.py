"""Original ordinary npm lookup with explicit latest, deprecation and stability metadata."""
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
SCENARIOS=('base','latest_lower','latest_older_than_current','latest_observed_absent','current_absent','deprecated_target_current_clean','deprecated_current',
           'deprecated_target_current_absent','all_deprecated','unstable_target','unstable_current','prerelease_targets','max_major_increment_boundary')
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
import {getDependency as npmGetDependency} from './lib/modules/datasource/npm/get.ts';
import {addMetaData} from './lib/modules/datasource/metadata.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import * as versioning from './lib/modules/versioning/index.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveCurrentVersion} from './lib/workers/repository/process/lookup/current.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {filterVersions} from './lib/workers/repository/process/lookup/filter.ts';
import * as memCache from './lib/util/cache/memory/index.ts';
const {dir,raw,sourceRows,now,scenarios}=JSON.parse(readFileSync(process.env.ORDINARY_METADATA_INPUT,'utf8'));
GlobalConfig.set({localDir:dir});Settings.defaultZone='utc';Settings.now=()=>now*1000;mock.timers.enable({apis:['Date'],now:now*1000});
const {config:resolved}=await resolveConfigPresets(json5.parse(raw));const full=mergeChildConfig(getConfig(),resolved);const manager=getManagerConfig(full,'npm');
const canonical=x=>Array.isArray(x)?x.map(canonical):x&&typeof x==='object'?Object.fromEntries(Object.keys(x).sort().map(k=>[k,canonical(x[k])])):x;
const rawRulesText=JSON.stringify(canonical(resolved.packageRules));const digest=createHash('sha256').update(rawRulesText).digest('hex');
const sources=new Map();
for(const row of sourceRows){
 if(row.status!=='observed')continue;
 const endpoint='https://example.invalid/';const metadata=await npmGetDependency({getJson:async(url,opts,schema)=>{
  if(!url.startsWith(endpoint)||decodeURIComponent(url.slice(endpoint.length))!==row.name)throw Error('unexpected source metadata identity');
  return {body:schema.parse({name:row.name,versions:{[row.version]:row.source_fields},'dist-tags':{latest:row.version}}),headers:{'cache-control':'public'}};
 }},endpoint,row.name);
 if(!metadata||metadata.releases.length!==1||metadata.releases[0].version!==row.version)throw Error('exact source record mismatch');
 addMetaData(metadata,'npm',row.name);sources.set(row.name+'@'+row.version,metadata.sourceUrl??null);
}
const [file]=await extractAllPackageFiles(manager,['package.json']);const deps=file.deps.filter(d=>['dependencies','devDependencies'].includes(d.depType));
for(const dep of deps)normalizeDepNames(dep);
let active=null,calls=0;const orig=NpmDatasource.prototype.getReleases;
NpmDatasource.prototype.getReleases=async function(config){if(!active||config.packageName!==active.name)throw Error('unexpected release request');calls++;return structuredClone(active.response);};
const timestamp=new Date((now-1000000)*1000).toISOString();
const release=(version,isDeprecated=null,isStable=null)=>({version,releaseTimestamp:timestamp,
 ...(isDeprecated===null?{}:{isDeprecated}),...(isStable===null?{}:{isStable})});
const row=r=>({version:r.version,deprecated:r.isDeprecated??null,source_stable:r.isStable??null,published:r.releaseTimestamp?Math.floor(Date.parse(r.releaseTimestamp)/1000):null});
const update=u=>({type:u.updateType,bucket:u.bucket??null,release:u.newVersion??null,next:u.newValue??null,pending:u.pendingChecks??false,pending_versions:u.pendingVersions??[],lockfile_update:u.isLockfileUpdate??false});
const reports=[];
try{
 for(const dep of deps){
  const locked=dep.lockedVersion??dep.currentValue;const sourceUrl=sources.get(dep.packageName+'@'+locked);
  if(!sourceUrl||dep.datasource!=='npm'||dep.depName!==dep.packageName||dep.skipReason)throw Error('unexpected actual direct declaration');
  const actual=applyDatasourceDefaultConfig(mergeChildConfig(manager,{...dep,manager:'npm',packageFile:'package.json'}));actual.versioning??=getDefaultVersioning(actual.datasource);
  const pre=await applyPackageRules(actual,'pre-lookup');const post=await applyPackageRules({...pre,sourceUrl},'source-url');const api=versioning.get(pre.versioning);
  const strategy=resolveRangeStrategy(post);const [ma,mi,pa]=locked.split('.').map(Number),patch=`${ma}.${mi}.${pa+1}`,minor=`${ma}.${mi+1}.0`,major=`${ma+1}.0.0`;
  const cases=[];
  for(const scenario of scenarios){
   let releases=[release(locked),release(patch),release(minor),release(major)],latest=major;
   switch(scenario){
    case 'base':break;
    case 'latest_lower':latest=patch;break;
    case 'latest_older_than_current':latest='0.0.0';releases.unshift(release(latest));break;
    case 'latest_observed_absent':latest=null;break;
    case 'current_absent':releases=[release(patch),release(minor),release(major)];break;
    case 'deprecated_target_current_clean':releases=[release(locked,false),release(patch,true),release(minor,false),release(major,true)];break;
    case 'deprecated_current':releases=[release(locked,true),release(patch,true),release(minor,false),release(major,true)];break;
    case 'deprecated_target_current_absent':releases=[release(patch,true),release(minor,false),release(major,true)];break;
    case 'all_deprecated':releases=[release(locked,true),release(patch,true),release(minor,true),release(major,true)];break;
    case 'unstable_target':releases=[release(locked,null,true),release(patch,null,false),release(minor,null,true),release(major,null,false)];break;
    case 'unstable_current':releases=[release(locked,null,false),release(`${patch}-alpha.1`),release(patch,null,true),release(minor,null,false),release(major,null,true)];break;
    case 'prerelease_targets':releases=[release(locked),release(`${patch}-alpha.1`),release(`${minor}-alpha.1`),release(`${major}-alpha.1`)];latest=`${major}-alpha.1`;break;
    case 'max_major_increment_boundary':latest=`${ma+501}.0.0`;releases=[release(locked),release(patch),release(`${ma+500}.0.0`),release(latest)];break;
   }
   const response={sourceUrl,releases,tags:latest===null?{}:{latest},respectLatest:true};
   const datasourceFiltered=applyDatasourceFilters(structuredClone(response),pre).releases;const all=datasourceFiltered.filter(r=>api.isVersion(r.version));
   const lookupCurrent=resolveCurrentVersion(dep.currentValue,dep.lockedVersion,api,strategy,latest??undefined,all);
   const filtered=lookupCurrent?filterVersions(post,lookupCurrent,latest??undefined,all,api).filter(r=>api.isCompatible(r.version,dep.currentValue)):[];
   memCache.init();active={name:dep.packageName,response};const before=calls;const result=(await lookupUpdates(pre)).unwrapOrThrow();
   if(calls!==before+1||result.skipReason==='internal-error'||result.warnings.length)throw Error('unexpected source lookup result '+dep.depName+' '+scenario);
   cases.push({scenario,latest,raw:releases.map(row),after_datasource:all.map(row),lookup_current:lookupCurrent??null,reported_current:result.currentVersion??null,fixed:result.fixedVersion??null,
    source_filter:filtered.map(r=>r.version),lookup_updates:result.updates.map(update),skip:result.skipReason??null});
  }
  reports.push({dep_type:dep.depType,name:dep.depName,package_name:dep.packageName,declared:dep.currentValue,locked,current_lock_from_extraction:dep.lockedVersion??null,source_url:sourceUrl,
   pre_versioning:pre.versioning,post_versioning:post.versioning,strategy,filter_policy:{respect_latest:post.respectLatest??null,ignore_deprecated:post.ignoreDeprecated??null,ignore_unstable:post.ignoreUnstable??null,
    max_major_increment:post.maxMajorIncrement??null,allowed_versions:post.allowedVersions??null,follow_tag:post.followTag??null},cases});
 }
}finally{NpmDatasource.prototype.getReleases=orig;memCache.reset();}
console.log(JSON.stringify({catalog_count:resolved.packageRules.length,catalog_digest:digest,raw_rules_text:rawRulesText,mocked_lookup_calls:calls,reports}));
"""


def rank(value):
    base,sep,_=value.partition('-');return (*map(int,base.split('.')),not sep)


def stable(version,source,mode):
    return rank(version)[-1] and source is not False and (mode!='node' or rank(version)[0]==26)


def matches(value,declared):
    v=rank(value)
    if not v[-1]:return False
    if not declared.startswith('^'):return value==declared
    floor=rank(declared[1:]);return v>=floor and (v[0]==floor[0] if floor[0]!=0 else v[:2]==floor[:2] if floor[1]!=0 else v[:3]==floor[:3])


def current_for(row,case):
    lock=row['current_lock_from_extraction'];declared=row['declared'];strategy=row['strategy'];latest=case['latest'];all=case['after_datasource']
    if strategy=='update-lockfile' and lock is not None:return lock
    if strategy!='update-lockfile' and not declared.startswith('^') and any(r['version']==declared for r in all):return declared
    for versions in ([r['version'] for r in all if r['deprecated'] is not True],[r['version'] for r in all]):
        accepted=[v for v in versions if matches(v,declared)]
        if len(accepted)==1:return accepted[0]
        if latest is not None and matches(latest,declared):accepted=[v for v in accepted if rank(v)<=rank(latest)]
        if strategy=='pin':
            if lock is not None:return lock
            if accepted:return max(accepted,key=rank)
        elif strategy=='bump':
            if accepted:return min(accepted,key=rank)
        else:
            if accepted:return max(accepted,key=rank)
            if not declared.startswith('^'):return declared
    return None


def filter_expected(row,case):
    current=case['lookup_current'];policy=row['filter_policy'];mode=row['post_versioning'];latest=case['latest'];all=case['after_datasource']
    if current is None:return []
    current_row=next((r for r in all if r['version']==current),None);current_rank=rank(current)
    result=[]
    for release in all:
        value=release['version'];target=rank(value)
        if target<=current_rank:continue
        if policy['ignore_deprecated'] and current_row is not None and current_row['deprecated'] is not True and release['deprecated'] is True:continue
        if policy['max_major_increment'] and target[0]-current_rank[0]>policy['max_major_increment']:continue
        if policy['respect_latest'] and latest is not None and current_rank<=rank(latest)<target:continue
        if policy['ignore_unstable'] and not stable(value,release['source_stable'],mode):
            if current_row is not None and stable(current,current_row['source_stable'],mode):continue
            if target[0]!=current_rank[0] or (mode!='node' and target[:3]!=current_rank[:3]):continue
        result.append(value)
    return result


def verify_rows(results,source_rows):
    observed={(r['name'],r['version']) for r in source_rows if r['status']=='observed' and r['name']!='pnpm'};seen=set()
    for project,result in results.items():
        equal(result['catalog_count'],793 if project==ESLINT else 796);equal(digest(result['raw_rules_text']),result['catalog_digest']);equal(len(result['reports']),14 if project==ESLINT else 5)
        equal(result['mocked_lookup_calls'],len(result['reports'])*len(SCENARIOS))
        for row in result['reports']:
            seen.add((row['name'],row['locked']));require(row['name']==row['package_name'] and row['source_url']);equal(row['pre_versioning'],row['post_versioning']);require(row['post_versioning'] in ('npm','node'))
            policy=row['filter_policy'];require(policy['allowed_versions'] is None and policy['follow_tag'] is None);equal([policy['respect_latest'],policy['ignore_deprecated'],policy['ignore_unstable'],policy['max_major_increment']],[True,True,True,500])
            equal([c['scenario'] for c in row['cases']],list(SCENARIOS))
            for case in row['cases']:
                equal(case['raw'],case['after_datasource']);equal(case['lookup_current'],current_for(row,case));equal(case['source_filter'],filter_expected(row,case))
    require(seen==observed and len(seen)==19)


def capture(root,public,sources):
    verify(root);raw_sources=sources.read_bytes();equal(hashlib.sha256(raw_sources).hexdigest(),SOURCES_SHA);source_rows=load(raw_sources)['rows']
    inv=load((ROOT/'fixtures/public-corpus.json').read_bytes());results={}
    for project,profile in PROFILES.items():
        files=read_files(public/project,inv[project]['files']);lock=profile['lock']
        with TemporaryDirectory() as dirname:
            directory=Path(dirname)
            for name in ('package.json',lock):(directory/name).write_text(files[name])
            inp=directory/'probe.json';inp.write_text(json.dumps(dict(dir=dirname,raw=files['renovate.json5'],sourceRows=source_rows,now=NOW,scenarios=SCENARIOS)))
            p=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={directory}','--input-type=module','-e',PROBE],cwd=root,
             env={'PATH':os.environ['PATH'],'TZ':'UTC','LOG_LEVEL':'fatal','RENOVATE_X_IGNORE_RE2':'true','ORDINARY_METADATA_INPUT':str(inp)},capture_output=True,check=True,timeout=180)
        result=load(p.stdout);equal(result['catalog_digest'],profile['catalog_sha256']);result['basis']=dict(config_sha256=digest(files['renovate.json5']),manifest_sha256=digest(files['package.json']),lock_sha256=digest(files[lock]),source_sha256=SOURCES_SHA);results[project]=result
    verify_rows(results,source_rows)
    return dict(revision=REVISION,source_only=True,native_checked=False,synthetic_release_catalog=True,actual_latest_or_deprecation_verified=False,results=results)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('public',type=Path);p.add_argument('--sources',type=Path,default=ROOT/'fixtures/best-practices-audit/public-npm-current-sources.reference.json');p.add_argument('--show-rows',action='store_true');a=p.parse_args()
    try:
        r=capture(a.root,a.public,a.sources)
        if not a.show_rows:
            results=r.pop('results');rows=[x for result in results.values() for x in result['reports']];cases=[c for x in rows for c in x['cases']];r.update(profiles=len(results),actual_current_identities=len(rows),source_lookup_calls=len(cases),source_filtered_candidates=sum(len(c['source_filter']) for c in cases),raw_current_drift=sum(c['lookup_current']!=x['locked'] for x in rows for c in x['cases']),source_lookup_updates=sum(len(c['lookup_updates']) for c in cases))
        print(json.dumps(r,sort_keys=True))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):sys.exit('fixed original ordinary release metadata comparison failed')

if __name__=='__main__':main()
