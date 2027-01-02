"""Actual fixed complete public tree manager matching and extraction witness.

Uses the pinned original source and actual public-tree path list with only
verified captured contents. SCM enumeration is a local immutable fixture;
no registry, workflow, runtime, artifact, provider, or external operations.
The earlier supplied-seven-files compatibility gate is unaffected.
"""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from best_practices_composite_oracle import ROOT,digest
from best_practices_oracle import equal
from compare import REVISION,load,require
from groups_oracle import verify
from public_corpus import read_files

TREE_SHA='5717500517c612f300260b13f0786b73fec233633e99f9facb718c84a3b3a989'
SUPPLIED_SOURCE_SHA='3e3533e1b1914a6da70b269bd16c41a05f0607f1b8c338d38f16b9ddcfe869da'

def read_prior(path):
    raw=path.read_bytes();equal(hashlib.sha256(raw).hexdigest(),SUPPLIED_SOURCE_SHA);prior=load(raw);equal(prior['revision'],REVISION);return prior
PROBE=r"""
import {readFileSync,writeFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {mock} from 'node:test';
import {Settings} from 'luxon';
import json5 from 'json5';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig,mergeChildConfig,applyDatasourceDefaultConfig} from './lib/config/index.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {getEnabledManagersList} from './lib/modules/manager/index.ts';
import {isCustomManager} from './lib/modules/manager/custom/index.ts';
import {getMatchingFiles} from './lib/workers/repository/extract/file-match.ts';
import {extractAllDependencies} from './lib/workers/repository/extract/index.ts';
import {coerceArray} from './lib/util/array.ts';
import {platformScmImpls,setPlatformScmApi} from './lib/modules/platform/scm.ts';
import {getDefaultVersioning,getDatasourceFor} from './lib/modules/datasource/common.ts';
import {NpmDatasource} from './lib/modules/datasource/npm/index.ts';
import {NodeVersionDatasource} from './lib/modules/datasource/node-version/index.ts';
import {fetchUpdates} from './lib/workers/repository/process/fetch.ts';
import {flattenUpdates} from './lib/workers/repository/updates/flatten.ts';
import {branchifyUpgrades} from './lib/workers/repository/updates/branchify.ts';
import {getNodeUpdate} from './lib/modules/manager/npm/post-update/node-version.ts';
import {updateDependency} from './lib/modules/manager/npm/update/dependency/index.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
import * as memCache from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
const input=JSON.parse(readFileSync(process.env.ORIGINAL_COMPLETE_TREE_INPUT,'utf8'));
const {dir,config,allFiles,captured}=input;
GlobalConfig.set({localDir:dir});
const {config:resolved}=await resolveConfigPresets(json5.parse(config));
const full=mergeChildConfig({...getConfig(),semanticCommits:'disabled',baseBranch:'main',errors:[],warnings:[]},resolved);
const matched=[];
const managerList=getEnabledManagersList(full.enabledManagers);
for (const manager of managerList) {
  const cfg=getManagerConfig(full,manager);cfg.manager=manager;
  const configs=isCustomManager(manager)?coerceArray(full.customManagers).filter(m=>m.customType===manager).map(m=>mergeChildConfig(cfg,m)):[cfg];
  for (const [ordinal,c] of configs.entries()) {
    const paths=getMatchingFiles(c,allFiles);
    if(paths.length)matched.push({manager,ordinal,paths});
  }
}
const absent=[...new Set(matched.flatMap(m=>m.paths).filter(p=>!captured.includes(p)))].sort();
if(absent.length) {
 console.log(JSON.stringify({matched,missing_content_matches:absent,inventory:null,pre_lookup_policy:null}));process.exit(0);
}
// The only SCM operation source extraction may invoke is enumerating
// the pre-approved immutable public tree; a missing method fails closed.
platformScmImpls.set('local',class FixtureScm {async getFileList(){return [...allFiles];}});
setPlatformScmApi('local');
const source=await extractAllDependencies(full);
const inventory=[],preLookup=[],files=[];
for (const [manager,rows] of Object.entries(source.packageFiles)) {
 const cfg=getManagerConfig(full,manager);
 for (const p of rows) {
  files.push({manager,path:p.packageFile,dependency_count:p.deps.length,lock_files:p.lockFiles??[],skip_artifacts:p.skipArtifacts??null,manager_data:p.managerData??null});
  for (const [ordinal,d] of p.deps.entries()) {
   const row={manager,file:p.packageFile,ordinal,name:d.depName??null,package_name:d.packageName??null,dep_type:d.depType??null,datasource:d.datasource??null,current_value:d.currentValue??null,current_digest:d.currentDigest??null,locked:d.lockedVersion??null,versioning:d.versioning??null,extraction_skip:d.skipReason??null,skip_stage:d.skipStage??null,extract_version:d.extractVersion??null,replace_string:d.replaceString??null,file_replace_position:d.fileReplacePosition??null};
   inventory.push(row);
   if(d.skipReason||!d.datasource){preLookup.push({manager,file:p.packageFile,ordinal,status:d.skipReason?'extraction_skip':'missing_datasource'});continue;}
   const candidate=applyDatasourceDefaultConfig(mergeChildConfig(cfg,{...d,manager,packageFile:p.packageFile}));
   candidate.versioning??=getDefaultVersioning(candidate.datasource);
   const pre=await applyPackageRules(candidate,'pre-lookup');
   preLookup.push({manager,file:p.packageFile,ordinal,status:'observed_pre_lookup_only',versioning:pre.versioning??null,range_strategy:pre.rangeStrategy??null,minimum_release_age:pre.minimumReleaseAge??null,group_name:pre.groupName??null,group_slug:pre.groupSlug??null,automerge:pre.automerge??false,platform_automerge:pre.platformAutomerge??true,automerge_type:pre.automergeType??'pr',enabled:pre.enabled??true,source_url_verified:false,actual_registry_verified:false});
  }
 }
}


const reports=[];
const sourceHash=text=>createHash('sha256').update(text).digest('hex');
const sourcePreimage=input.collectArtifacts?new Map(captured.map(p=>[p,readFileSync(dir+'/'+p,'utf8')])):null;
function restoreSourcePreimage(){
 if(!sourcePreimage)return;
 for(const [p,text] of sourcePreimage)writeFileSync(dir+'/'+p,text,'utf8');
}
// This mirrors only the source file-update calls from getUpdatedPackageFiles.
// It intentionally does NOT call the source artifact/lock worker, execute a
// workflow, apply runtime bump commands, or invoke a provider. doAutoReplace
// itself does local writes for dependency re-extraction; those writes are
// restricted to this branch's disposable, hash-bound fixture directory.
async function sourceArtifactBranch(branch){
 if(!sourcePreimage)throw Error('inert source preimage absent');
 restoreSourcePreimage();
 const steps=[],expected=new Set(),changed=[];
 let firstUpdate=true,complete=true;
 try {
  for(const u of branch.upgrades){
   const path=u.packageFile,manager=u.manager;
   const step={manager,file:path,dep_index:u.depIndex??null,name:u.depName??null,type:u.updateType,new_name:u.newName??null,new_value:u.newValue??null,new_digest:u.newDigest??null};
   if(u.updateType==='lockFileMaintenance'||u.isLockFileMaintenance||u.isLockfileUpdate){
    steps.push({...step,status:'held_lock_worker_not_invoked'});continue;
   }
   if(!sourcePreimage.has(path)||!['npm','nodenv','github-actions','regex'].includes(manager)||u.bumpVersion)throw Error('unexpected source literal owner/bump');
   expected.add(path);
   const before=readFileSync(dir+'/'+path,'utf8');
   let after;
   try {
    after=manager==='npm'?updateDependency({fileContent:before,packageFile:path,upgrade:u}):await doAutoReplace(u,before,false,firstUpdate);
   }catch(error){
    steps.push({...step,status:'held_source_literal_edit_failed',error_kind:error?.name??'Error'});complete=false;break;
   }
   if(manager!=='npm')firstUpdate=false;
   if(typeof after!=='string'||!after){steps.push({...step,status:'held_source_literal_edit_failed'});complete=false;break;}
   writeFileSync(dir+'/'+path,after,'utf8');
   steps.push({...step,status:before===after?'unchanged':'changed',before_sha256:sourceHash(before),after_sha256:sourceHash(after)});
  }
  for(const [path,before] of sourcePreimage){
   const after=readFileSync(dir+'/'+path,'utf8');
   if(before===after)continue;
   if(!expected.has(path))throw Error('source wrote an unrelated fixture path '+path);
   changed.push({path,before_sha256:sourceHash(before),after_sha256:sourceHash(after),contents:after});
  }
  return {branch:branch.branchName,source_literal_sequence_complete:complete,steps,changed_files:changed,lock_worker_executed:false,actual_registry_verified:false,artifact_complete:false,executable:false};
 } finally {restoreSourcePreimage();}
}
if(input.catalogCases){
 const allowed=new Set(['npm','node-version','github-tags','github-releases','docker']);
 for(const row of inventory)if(!row.extraction_skip&&row.datasource&&!allowed.has(row.datasource))throw Error('unbound datasource type for witness');
 Settings.defaultZone='utc';Settings.now=()=>input.now*1000;mock.timers.enable({apis:['Date'],now:input.now*1000});
 let catalog=new Map(),calls=new Map(),digestCalls=[];
 const restore=[];
 const patch=(obj,key,fn)=>{const old=obj[key];restore.push(()=>{obj[key]=old});obj[key]=fn;};
 const lookup=(datasource)=>async function(c){
  const key=datasource+'|'+c.packageName;
  const data=catalog.get(key);if(!data)throw Error('unexpected finite lookup '+key);
  calls.set(key,(calls.get(key)??0)+1);return structuredClone(data);
 };
 for(const ds of ['github-tags','github-releases','docker'])patch(getDatasourceFor(ds),'getReleases',lookup(ds));
 patch(NpmDatasource.prototype,'getReleases',lookup('npm'));
 patch(NodeVersionDatasource.prototype,'getReleases',lookup('node-version'));
 patch(getDatasourceFor('github-runners'),'getReleases',async()=>{throw Error('unexpected runner lookup');});
 for(const ds of ['github-tags','docker']){
  patch(getDatasourceFor(ds),'getDigest',async(c,value)=>{
   const key=ds+'|'+c.packageName;const resolved=value??c.currentValue;
   const data=catalog.get(key);const digest=data?.releases.find(r=>r.version===resolved)?.newDigest;
   if(!digest)throw Error('unbound finite digest '+key+' '+resolved);
   digestCalls.push({key,value:resolved,digest});return digest;
  });
 }
 const update=(u)=>({manager:u.manager??null,file:u.packageFile??null,dep_type:u.depType??null,name:u.depName??null,type:u.updateType,bucket:u.bucket??null,current_value:u.currentValue??null,current_version:u.currentVersion??null,current_digest:u.currentDigest??null,release:u.newVersion??null,value:u.newValue??null,digest:u.newDigest??null,pending:u.pendingChecks??false,pending_versions:u.pendingVersions??[],lockfile_update:u.isLockfileUpdate??false,source_is_bump:u.isBump??false,replace_position:u.fileReplacePosition??null,replace_string:u.replaceString??null,new_name:u.newName??null,new_package_name:u.newPackageName??null,replacement_name:u.replacementName??null,replacement_version:u.replacementVersion??null,datasource:u.datasource??null,source_url:u.sourceUrl??null});
 const flattened=(u)=>({...update(u),source_branch_name:u.branchName,source_group_name:u.groupName??null,source_group_slug:u.groupSlug??null,source_automerge:u.automerge,source_platform_automerge:u.platformAutomerge,source_automerge_type:u.automergeType,source_minimum_group_size:u.minimumGroupSize});
 try{
  for(const scenario of input.catalogCases){
   catalog=new Map(scenario.responses.map(r=>[r.key,r.response]));calls=new Map();digestCalls=[];memCache.init();
   const packages=structuredClone(source.packageFiles);
   await fetchUpdates(full,packages);
   const observed=[];
   for(const [manager,rows] of Object.entries(packages))for(const p of rows)for(const [ordinal,d] of p.deps.entries()){
    if((d.warnings??[]).length||d.skipReason==='internal-error'||d.lookupFailed)throw Error('source finite lookup failed '+manager+'/'+p.packageFile+'/'+ordinal+' '+JSON.stringify([d.skipReason,d.warnings]));
    observed.push({manager,file:p.packageFile,ordinal,name:d.depName??null,source_current:d.currentVersion??null,source_url:d.sourceUrl??null,skip_reason:d.skipReason??null,updates:(d.updates??[]).map(update)});
   }
   const flat=await flattenUpdates(full,structuredClone(packages));
   const planned=await branchifyUpgrades(full,structuredClone(packages));
   if(planned.errors.length||planned.warnings.length)throw Error('source finite branchify error '+JSON.stringify([planned.errors,planned.warnings]));
   const branches=planned.branches.map(b=>({name:b.branchName,group:b.groupName??null,slug:b.groupSlug??null,auto:b.automerge,platform:b.platformAutomerge,mode:b.automergeType,minimum_group_size:b.minimumGroupSize,pending:b.pendingChecks??false,members:b.upgrades.map(update),node_runtime_constraint:getNodeUpdate(b.upgrades)??null}));
   const report={scenario:scenario.name,now:input.now,common_response_count:catalog.size,mocked_response_calls:[...calls],digest_claim_calls:digestCalls,observed,flattened:flat.map(flattened),branches,synthetic_release_catalog:true,actual_registry_verified:false,artifact_complete:false,executable:false};
   if(input.collectBranchLimits){
    const {calcLimit}=await import('./lib/workers/global/limits.ts');
    const limits=c=>({branch_concurrent_limit:c.branchConcurrentLimit??null,branch_limit_present:c.branchConcurrentLimit!==undefined,
      pr_concurrent_limit:c.prConcurrentLimit??null,pr_hourly_limit:c.prHourlyLimit??null});
    report.source_branch_limits=planned.branches.map(b=>{
      if(b.isVulnerabilityAlert)throw Error('nonordinary fixed source branch limit');
      return {source_branch:b.branchName,...limits(b),ordinary_branch_limit:calcLimit(b.upgrades,'branchConcurrentLimit'),
        ordinary_pr_concurrent_limit:calcLimit(b.upgrades,'prConcurrentLimit'),ordinary_pr_hourly_limit:calcLimit(b.upgrades,'prHourlyLimit'),
        members:b.upgrades.map(u=>({identity:update(u),...limits(u)}))};
    });
   }
   if(input.collectPriority){
    // Fixed ordinary source branches only. No alert or platform worker.
    const {sortBranches}=await import('./lib/workers/repository/process/sort.ts');
    const rows=planned.branches.map(b=>{
     if(b.isVulnerabilityAlert || !b.branchName || !b.prTitle || !b.updateType || !Number.isSafeInteger(b.prPriority??0))throw Error('nonordinary source branch ordering input');
     return {source_branch:b.branchName,pr_priority:b.prPriority??0,update_type:b.updateType,pr_title:b.prTitle};
    });
    const ordered=planned.branches.slice();sortBranches(ordered);
    report.source_priority={rows,order:ordered.map(b=>b.branchName)};
   }
   if(input.collectManualLabels){
    const labels=c=>({rebase_label:c.rebaseLabel??null,stop_updating_label:c.stopUpdatingLabel??null});
    report.source_manual_labels=planned.branches.map(b=>({source_branch:b.branchName,
     ...labels(b),members:b.upgrades.map(u=>({identity:update(u),...labels(u)}))}));
   }
   if((input.collectHistory && scenario.name==='common_currents') || input.collectHistoryAll){
    // Observe generated values, not a guessed policy from updateType.
    // This does not call prAlreadyExisted or a platform adapter.
    const flags=c=>({recreate_when:c.recreateWhen??null,recreate_closed:c.recreateClosed??null});
    report.source_history=planned.branches.map(b=>({
     source_branch:b.branchName, base_branch:b.baseBranch??null, pr_title:b.prTitle,
     branch_prefix:b.branchPrefix??null, branch_prefix_old:b.branchPrefixOld??null,
     ...flags(b), members:b.upgrades.map(u=>({identity:update(u),...flags(u)})),
    }));
   }
   if(input.collectPureSections){
    // Independent pure source sections only. Do not call getPrBody,
    // warnings, changelogs, enrichment, platform or artifact workers.
    const {getPrConfigDescription}=await import('./lib/workers/repository/update/pr/body/config-description.ts');
    const {getPrNotes,getPrExtraNotes}=await import('./lib/workers/repository/update/pr/body/notes.ts');
    const {getControls}=await import('./lib/workers/repository/update/pr/body/controls.ts');
    const {getPrFooter}=await import('./lib/workers/repository/update/pr/body/footer.ts');
    const defaults=getConfig();
    report.source_pure_sections=planned.branches.map(b=>{
     const identity={source_branch:b.branchName,base_branch:b.baseBranch,pr_title:b.prTitle,
       member_count:b.upgrades.length,members:b.upgrades.map(update)};
     if(!b.prBodyTemplate||b.prBodyTemplate!==defaults.prBodyTemplate||b.prHeader||
        b.prFooter!==defaults.prFooter||b.warnings?.length||b.hasReleaseNotes||
        b.upgrades.some(u=>u.hasReleaseNotes||u.changelogContent!=null||u.logJSON!=null))
      return {...identity,status:'held_outside_fixed_pure_section_profile'};
     // packageFiles remains attached, but no section here reads its warning
     // or release metadata. The full-body guard stays separately held.
     return {...identity,status:'observed_pure_sections_only',settings:{
       update_type:b.updateType,is_pin:b.isPin??false,automerge:b.automerge,
       automerged_previously:b.automergedPreviously??false,timezone:b.timezone??null,
       schedule:b.schedule??null,automerge_schedule:b.automergeSchedule??null,
       rebase_when:b.rebaseWhen??null,stop_updating:b.stopUpdating??false,
       recreate_closed:b.recreateClosed,has_git_ref:b.upgrades.some(u=>!!u.gitRef),
       members_with_notes:b.upgrades.filter(u=>!!u.prBodyNotes?.length).length,
      },sections:{configuration:getPrConfigDescription(b),notes:getPrNotes(b),
       extra_notes:getPrExtraNotes(b),controls:getControls(),footer:getPrFooter(b)}};
    });
   }
   if((input.collectPresentation && scenario.name==='common_currents') || input.collectPresentationAll){
    // Materialize linked upgrade metadata through the unmodified source.
    // Disable only final body assembly; no platform adapter is needed.
    const {getPrBody}=await import('./lib/workers/repository/update/pr/body/index.ts');
    const {getPrUpdatesTable}=await import('./lib/workers/repository/update/pr/body/updates-table.ts');
    const {defaultConfig:npm}=await import('./lib/modules/manager/npm/index.ts');
    const defaults=getConfig();
    const definition=(header,value)=>{
     if(value===defaults.prBodyDefinitions[header])return 'default';
     if(header==='Change' && value===npm.prBodyDefinitions.Change)return 'npm_diff';
     if(header==='Change' && value===defaults.lockFileMaintenance.prBodyDefinitions.Change)return 'lock_refresh';
     if(!value)return 'empty';
     return 'other:'+createHash('sha256').update(value).digest('hex');
    };
    report.source_presentation=planned.branches.map(branch=>{
     const view={...branch,prBodyTemplate:'',upgrades:branch.upgrades.map(u=>({...u}))};
     if(getPrBody(view,{debugData:{}},full)!=='')throw Error('unexpected final PR body');
     return {
      source_branch:branch.branchName, commit_message:branch.commitMessage, pr_title:branch.prTitle,
      pr_body_columns:branch.prBodyColumns, pr_updates_table:getPrUpdatesTable(view),
      labels:branch.labels??[],add_labels:branch.addLabels??[],reviewers:branch.reviewers??[],
      additional_reviewers:branch.additionalReviewers??[],assignees:branch.assignees??[],
      members:view.upgrades.map(u=>({
       identity:update(u), package_name:u.packageName??null,
       commit_body_table:u.commitBodyTable??false, display_from:u.displayFrom, display_to:u.displayTo,
       display_pending:u.displayPending, pr_body_columns:u.prBodyColumns,
       definitions:branch.prBodyColumns.map(h=>definition(h,u.prBodyDefinitions?.[h])),
      }))
     };
    });
    if(input.collectStaticBody){
     // Only the formatter and its bounds are exposed through the local
     // fixture adapter. Never initialize a platform or run ensurePr.
     const {default:platforms}=await import('./lib/modules/platform/api.ts');
     const {setPlatformApi}=await import('./lib/modules/platform/index.ts');
     const {prepareLabels}=await import('./lib/workers/repository/update/pr/labels.ts');
     const {updatePrDebugData}=await import('./lib/workers/repository/update/pr/index.ts');
     const local=platforms.get('local'),github=platforms.get('github');
     const format=(branch,platform)=>{
      const {massageMarkdown,maxBodyLength,labelCharLimit}=platform;
      platforms.set('local',{massageMarkdown,maxBodyLength,labelCharLimit});
      setPlatformApi('local');
      const view={...branch,upgrades:branch.upgrades.map(u=>({...u}))};
      const debug=updatePrDebugData(view.baseBranch,prepareLabels(view),undefined);
      return {body:getPrBody(view,{debugData:debug},view),debug};
     };
     try{
      if(local.maxBodyLength()!==Infinity||github.maxBodyLength()!==50000)throw Error('unknown format limit');
      report.source_static_body=planned.branches.map(b=>{
       if(!b.prBodyTemplate||b.prBodyTemplate!==defaults.prBodyTemplate||b.prHeader||
          b.prFooter!==defaults.prFooter||b.warnings?.length||b.hasReleaseNotes||
          b.upgrades.some(u=>u.hasReleaseNotes||u.changelogContent!=null||u.logJSON!=null))
        throw Error('outside fixed static body profile: '+b.branchName);
       const a=format(b,local),g=format(b,github);
       if(JSON.stringify(a.debug)!==JSON.stringify(g.debug))throw Error('debug metadata differs');
       return {
        source_branch:b.branchName,base_branch:b.baseBranch,pr_title:b.prTitle,
        member_count:b.upgrades.length,local_body:a.body,github_body:g.body,debug_data:a.debug,
        settings:{
         update_type:b.updateType,is_pin:b.isPin??false,automerge:b.automerge,
         automerged_previously:b.automergedPreviously??false,timezone:b.timezone??null,
         schedule:b.schedule??null,automerge_schedule:b.automergeSchedule??null,
         rebase_when:b.rebaseWhen??null,stop_updating:b.stopUpdating??false,
         recreate_closed:b.recreateClosed,has_git_ref:b.upgrades.some(u=>!!u.gitRef),
         members_with_notes:b.upgrades.filter(u=>!!u.prBodyNotes?.length).length,
        },
       };
      });
     }finally{platforms.set('local',local);setPlatformApi('local');}
    }
   }
   if(input.collectArtifacts){report.source_literal_artifact_witness=[];for(const b of planned.branches)report.source_literal_artifact_witness.push(await sourceArtifactBranch(b));}
   reports.push(report);
   memCache.reset();
  }
 }finally{for(const undo of restore.reverse())undo();memCache.reset();}
}
console.log(JSON.stringify({matched,missing_content_matches:[],inventory,files,pre_lookup_policy:preLookup,catalog_count:resolved.packageRules?.length??0,branch_witness:reports,actual_external_verified:false,artifact_complete:false,executable:false}));

"""

def blob_id(text,expected):
    raw=text.encode('utf-8');header=f'blob {len(raw)}\0'.encode();return (hashlib.sha1 if len(expected)==40 else hashlib.sha256)(header+raw).hexdigest()

def inputs(tree,public):
    tree_bytes=tree.read_bytes();equal(hashlib.sha256(tree_bytes).hexdigest(),TREE_SHA);t=load(tree_bytes)
    inv=load((ROOT/'fixtures/public-corpus.json').read_bytes());result={}
    for project,repo in t['repositories'].items():
        require(not repo['truncated']);rows={r['path']:r for r in repo['rows'] if r['type']=='blob'};require(len(rows)==20)
        files=read_files(public/project,inv[project]['files']);equal(len(files),repo['supplied_file_count'])
        for row in repo['additional_files']:
            require(row['path'] not in files);equal(digest(row['content']),row['sha256']);equal(row['blob_sha'],rows[row['path']]['sha']);files[row['path']]=row['content']
        for path,contents in files.items():
            r=rows[path];equal(blob_id(contents,r['sha']),r['sha']);equal(len(contents.encode()),r['size'])
        result[project]=(repo,rows,files)
    return result

def witness_catalogs(project,prior,checkout_v1_digest=None):
    cases=prior['results'][project]['reports'];out=[]
    now=cases[0]['now'];pi=project=='pi-speed-mode'
    for source_name,witness_name in [('current_only','common_currents'),('all_ready','all_ready'),('mixed_ready_pending','mixed_age')]:
        source=next(x for x in cases if x['scenario']==source_name)
        from copy import deepcopy
        responses={r['key']:deepcopy(r['response']) for r in source['response_catalogs']}
        def timestamp(age):
            from datetime import datetime,timezone
            return datetime.fromtimestamp(now-age,timezone.utc).isoformat(timespec='milliseconds').replace('+00:00','Z')
        ready=timestamp(1000000);pending=timestamp(1);advance=source_name!='current_only'
        def rel(version,i=0,**extra):return dict(version=version,releaseTimestamp=pending if source_name=='mixed_ready_pending' and i%2 else ready,**extra)
        def digest_claim(key,version,docker=False):
            h=hashlib.sha256 if docker else hashlib.sha1
            value=h(f'full-tree-synthetic:{witness_name}:{key}:{version}'.encode()).hexdigest()
            return 'sha256:'+value if docker else value
        def add_tag(key,current,old=None):
            pkg=key.split('|',1)[1];entries=[rel(current,newDigest=old or digest_claim(key,current),gitRef=current)]
            if advance:
                body=current.removeprefix('v');parts=list(map(int,body.split('.')));parts += [0]*(3-len(parts));ma,mi,pa=parts
                for i,tag in enumerate((f'v{ma}.{mi}.{pa+1}',f'v{ma}.{mi+1}.0',f'v{ma+1}.0.0'),1):
                    entries.append(rel(tag,i,newDigest=digest_claim(key,tag),gitRef=tag))
            responses[key]=dict(sourceUrl='https://github.com/'+pkg,registryUrl='https://github.com',releases=entries)
        if pi:
            add_tag('github-tags|zizmorcore/zizmor-action','v0.6.3','70fb788f84895a7701f5643d103d587e460b5c99')
            regex='github-releases|jdx/jactionlint';versions=['v2.3.0']+(['v2.3.1','v2.4.0','v3.0.0'] if advance else [])
            responses[regex]=dict(sourceUrl='https://github.com/jdx/jactionlint',releases=[rel(t,i) for i,t in enumerate(versions)])
            docker='docker|ghcr.io/zizmorcore/zizmor';versions=['v1.30.0']+(['v1.30.1','v1.31.0','v2.0.0'] if advance else [])
            responses[docker]=dict(sourceUrl='https://github.com/zizmorcore/zizmor',registryUrl='https://ghcr.io',releases=[rel(t,i,newDigest=digest_claim(docker,t,True)) for i,t in enumerate(versions)])
            versions=['v24.19.0']+(['v24.19.1','v24.20.0'] if advance else [])
        else:
            add_tag('github-tags|actions/checkout','v1',checkout_v1_digest if source_name=='current_only' else None)
            versions=['v14.15.0']+(['v14.15.1','v14.16.0','v15.0.0'] if advance else [])
        response=responses.setdefault('node-version|node',dict(sourceUrl='https://github.com/nodejs/node',releases=[]))
        existing={r['version'] for r in response['releases']}
        response['releases'].extend(rel(v,i,isStable=True) for i,v in enumerate(versions) if v not in existing)
        out.append(dict(name=witness_name,responses=[dict(key=k,response=v) for k,v in responses.items()]))
    return now,out

def catalog_evidence(prior):
    """Deterministic raw common synthetic input used by the measured source run."""
    results={}
    for project in sorted(prior['results']):
        now,cases=witness_catalogs(project,prior)
        for case in cases:
            canonical=json.dumps(case['responses'],ensure_ascii=False,sort_keys=True,separators=(',',':')).encode()
            case['response_catalogs_sha256']=hashlib.sha256(canonical).hexdigest()
        results[project]=dict(now=now,cases=cases)
    return dict(revision=REVISION,tree_fixture_sha256=TREE_SHA,supplied_source_fixture_sha256=SUPPLIED_SOURCE_SHA,synthetic_release_catalog=True,actual_registry_verified=False,artifact_complete=False,executable=False,results=results)

def replay_complete_tree_membership(report):
    """Independent finite replay; exact source multiplicity, not generic map proof."""
    by={};drops=Counter();equal_duplicates=0
    for row in report['flattened']:by.setdefault(row['source_branch_name'],[]).append(row)
    equal(list(by),[b['name']for b in report['branches']])
    for branch in report['branches']:
        seen={};kept=[]
        for row in by[branch['name']]:
            identity=(row['file'],row['name'],row['current_value']);old=seen.get(identity)
            if old is not None and old['value'] and old['value']!=row['value']:
                drops['first_declaration_value_collision']+=1
                continue
            if old is not None:
                equal([old['value'],old['digest']],[row['value'],row['digest']]);equal_duplicates+=1
            seen[identity]=row;kept.append(row)
        if any(not row['pending']for row in kept):
            drops['pending_member_in_ready_branch']+=sum(row['pending']for row in kept)
            kept=[row for row in kept if not row['pending']]
        require(kept and all(row['replace_position']is None for row in kept))
        kept=sorted(reversed(kept),key=lambda row:row['name']or '')
        equal([{k:row[k]for k in expected}for row,expected in zip(kept,branch['members'],strict=True)],branch['members'])
        first=kept[0]
        # Source eligibility is based on distinct displayed names/releases,
        # not the number of equal repeated occurrences.
        group_eligible=len({u['name']for u in kept})>1 or len({u['release']for u in kept})>1
        equal([branch['group'],branch['slug'],branch['pending'],branch['auto'],branch['platform'],branch['mode'],branch['minimum_group_size']],
              [first['source_group_name']if group_eligible else None,first['source_group_slug'],all(u['pending']for u in kept),all(u['source_automerge']for u in kept),first['source_platform_automerge'],first['source_automerge_type'],first['source_minimum_group_size']])
    return [drops['first_declaration_value_collision'],drops['pending_member_in_ready_branch'],equal_duplicates]

def critical_source_boundaries(project,result):
    reports={c['scenario']:c for c in result['branch_witness']}
    ready=reports['all_ready'];mixed=reports['mixed_age'];current=reports['common_currents']
    expected={'eslint-plugin-with-tsc-error':[[0,0,0],[2,0,0],[2,5,0]],'pi-speed-mode':[[0,0,0],[11,0,6],[11,3,6]]}
    equal([replay_complete_tree_membership(x)for x in (current,ready,mixed)],expected[project])
    def branch(report,name):
        return next(b for b in report['branches'] if b['name']==name)
    if project=='eslint-plugin-with-tsc-error':
        pins=branch(ready,'renovate/pin-dependencies')['members']
        require(any(m['manager']=='npm' and m['type']=='pin' for m in pins))
        equal([(m['file'],m['name'],m['type'],m['value']) for m in pins if m['manager']=='github-actions'],[('.github/workflows/build.yml','actions/checkout','pinDigest','v1')])
        for report in (ready,mixed):
            mixed_group=branch(report,'renovate/all-minor-patch')
            require(any(m['manager']=='npm' for m in mixed_group['members']))
            equal([(m['file'],m['type'],m['value']) for m in mixed_group['members'] if m['manager']=='nodenv'],[('.node-version','minor','14.16.0')])
            equal(mixed_group['node_runtime_constraint'],'14.16.0')
    else:
        for report in (current,ready,mixed):
            replacement=next(x for x in report['flattened'] if x['manager']=='regex' and x['type']=='replacement')
            equal([replacement['name'],replacement['current_value'],replacement['new_name'],replacement['value'],replacement['release']],['jdx/jactionlint','v2.3.0','jdx/arbitre','v3.0.0',None])
            require('JACTIONLINT_VERSION: v2.3.0' in replacement['replace_string'])
        for report in (ready,mixed):
            members=branch(report,'renovate/github-actions-non-major-updates')['members']
            repeated=[m for m in members if m['name']=='actions/checkout' and m['file']=='.github/workflows/workflow-lint.yml']
            equal(len(repeated),4);equal(len({(m['value'],m['digest'])for m in repeated}),1);require(all(m['replace_position'] is None for m in repeated))
            require(any(m['datasource']=='docker' for m in members))
        require(any(x['datasource']=='docker' and x['type']=='pinDigest' for x in current['flattened']))

def capture(root,tree,public,prior=None,collect_artifacts=False,checkout_v1_digest=None,*,collect_presentation=False,collect_history=False,collect_static_body=False,collect_priority=False,collect_history_all=False,collect_manual_labels=False,collect_branch_limits=False,collect_presentation_all=False,collect_pure_sections=False):
    if collect_priority:require(prior is not None and not collect_artifacts and checkout_v1_digest is None)
    if collect_history_all:require(prior is not None and not collect_artifacts and checkout_v1_digest is None)
    if collect_manual_labels:require(collect_history_all)
    if collect_branch_limits:require(prior is not None and not collect_artifacts and checkout_v1_digest is None)
    if collect_static_body:require(collect_history)
    if collect_history:require(collect_presentation)
    if collect_presentation or collect_presentation_all:
        require(prior is not None and checkout_v1_digest is None and not collect_artifacts)
    if collect_presentation_all:require(not collect_static_body and not collect_history)
    if collect_pure_sections:
        require(prior is not None and checkout_v1_digest is None and not collect_artifacts)
        require(not collect_presentation and not collect_presentation_all and not collect_static_body)
    if checkout_v1_digest is not None:
        require(prior is not None and len(checkout_v1_digest)==40 and all(c in "0123456789abcdef" for c in checkout_v1_digest))
    if collect_artifacts:require(prior is not None)
    verify(root);results={}
    for project,(repo,rows,files) in inputs(tree,public).items():
        with TemporaryDirectory() as dirname:
            d=Path(dirname)
            for filename,contents in files.items():
                target=d/filename;require(target.is_relative_to(d));target.parent.mkdir(parents=True,exist_ok=True);target.write_bytes(contents.encode())
            probe=d/'.complete-tree-probe.json';inp=dict(dir=dirname,config=files['renovate.json5'],allFiles=sorted(rows),captured=sorted(files))
            if prior is not None:
                inp['now'],inp['catalogCases']=witness_catalogs(project,prior,checkout_v1_digest)
            if collect_artifacts:inp['collectArtifacts']=True
            if collect_presentation:inp['collectPresentation']=True
            if collect_presentation_all:inp['collectPresentationAll']=True
            if collect_pure_sections:inp['collectPureSections']=True
            if collect_history:inp['collectHistory']=True
            if collect_static_body:inp['collectStaticBody']=True
            if collect_priority:inp['collectPriority']=True
            if collect_history_all:inp['collectHistoryAll']=True
            if collect_manual_labels:inp['collectManualLabels']=True
            if collect_branch_limits:inp['collectBranchLimits']=True
            probe.write_text(json.dumps(inp))
            permissions=['node','--permission','--allow-fs-read=.',f'--allow-fs-read={dirname}']
            if collect_artifacts:permissions.append(f'--allow-fs-write={dirname}')
            run=subprocess.run([*permissions,'--input-type=module','-e',PROBE],cwd=root,env={'PATH':os.environ['PATH'],'TZ':'UTC','LOG_LEVEL':'fatal','RENOVATE_X_IGNORE_RE2':'true','ORIGINAL_COMPLETE_TREE_INPUT':str(probe)},capture_output=True,timeout=180)
            if run.returncode:raise ValueError(f'{project}: {run.stderr.decode(errors="replace")[-2500:]}')
            result=load(run.stdout)
        result.update(commit=repo['commit'],tree=repo['tree'],blob_count=len(rows),captured_count=len(files),unmatched_uncaptured_paths=sorted(set(rows)-set(files)-{p for m in result['matched'] for p in m['paths']}))
        if result['inventory'] is not None:
            keys=[(r['manager'],r['file'],r['ordinal']) for r in result['inventory']];require(len(set(keys))==len(keys));equal(keys,[(r['manager'],r['file'],r['ordinal']) for r in result['pre_lookup_policy']]);require(not result['actual_external_verified'] and not result['artifact_complete'] and not result['executable'])
            result['metrics']=dict(declarations=len(keys),manager_counts=dict(Counter(r['manager'] for r in result['inventory'])),source_extraction_skips=dict(Counter(r['extraction_skip'] for r in result['inventory'] if r['extraction_skip'])),lookup_eligible=sum(not r['extraction_skip'] and r['datasource'] is not None for r in result['inventory']))
            expected_metrics={'eslint-plugin-with-tsc-error':(20,19,{'github-actions':2,'nodenv':1,'npm':17},{'invalid-version':1}),'pi-speed-mode':(30,22,{'github-actions':20,'nodenv':1,'npm':8,'regex':1},{'invalid-version':6,'unspecified-version':2})}
            equal([result['metrics'][k] for k in ('declarations','lookup_eligible','manager_counts','source_extraction_skips')],list(expected_metrics[project]))
            require(not result['missing_content_matches'])
            if prior is not None:
                old=prior['results'][project]['inventory']
                subset={(r['manager'],r['file']) for r in old}
                actual=[r for r in result['inventory'] if (r['manager'],r['file']) in subset]
                identity=('manager','file','dep_type','name','package_name','datasource','current_value','locked','current_digest','extraction_skip')
                equal(sorted([tuple(r[k] for k in identity) for r in old],key=repr),sorted([tuple(r[k] for k in identity) for r in actual],key=repr))
                expected_branches={'eslint-plugin-with-tsc-error':[(13,3,13,16),(35,16,33,16),(35,16,28,16)],'pi-speed-mode':[(7,4,7,13),(56,20,45,13),(56,20,42,13)]}
                for report,expected in zip(result['branch_witness'],expected_branches[project],strict=True):
                    equal([len(report['flattened']),len(report['branches']),sum(len(b['members'])for b in report['branches']),report['common_response_count']],list(expected))
                    equal(len(report['mocked_response_calls']),report['common_response_count']);require(not report['digest_claim_calls'])
                    require(not report['actual_registry_verified'] and not report['artifact_complete'] and not report['executable'])
                critical_source_boundaries(project,result)
        results[project]=result
    return dict(revision=REVISION,tree_fixture_sha256=TREE_SHA,supplied_source_fixture_sha256=None if prior is None else SUPPLIED_SOURCE_SHA,source_only=True,native_checked=False,source_url_verified=False,artifact_complete=False,executable=False,results=results)

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--reference-root',required=True,type=Path);parser.add_argument('--tree-json',required=True,type=Path);parser.add_argument('--public-root',required=True,type=Path);parser.add_argument('--supplied-source-json',type=Path);parser.add_argument('--source-literal-artifacts',action='store_true');parser.add_argument('--output',required=True,type=Path);a=parser.parse_args();prior=None if a.supplied_source_json is None else read_prior(a.supplied_source_json);r=capture(a.reference_root.resolve(),a.tree_json.resolve(),a.public_root.resolve(),prior,a.source_literal_artifacts);a.output.write_text(json.dumps(r,indent=2)+'\n');print(json.dumps({p:dict(matched=v['matched'],missing=v['missing_content_matches'],metrics=v.get('metrics')) for p,v in r['results'].items()},indent=2))
if __name__=='__main__':main()
