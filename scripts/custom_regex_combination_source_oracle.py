"""Bounded ordinary combination regex: fixed source extract, lookup, literal, fresh.

Exact pinned upstream ansible fixture plus controlled ordinary text examples.
All release metadata is explicitly synthetic and in memory. Only the fixed
literal formatter operates on inert scratch files; no package/tool/workflow,
provider, registry, Git, PR or remote operation. Source last-wins ambiguity is
observed extraction-only and is not admitted for native edit.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from best_practices_oracle import equal
from compare import REVISION,require
from groups_oracle import verify

SPEC='lib/modules/manager/custom/regex/index.spec.ts'
SPEC_SHA='e84dfe3417bba903ba00d477a110f51a7389b4f4057cf8263695c18b1da9a148'
FIXTURE='lib/modules/manager/custom/regex/__fixtures__/ansible.yml'
FIXTURE_SHA='86333cce3383d467dcaac80d73a86fdccd6bb007810f6aaf9304e37a7807e5b4'
NOW=1727740800


def digest(raw):return hashlib.sha256(raw).hexdigest()


def cases(root):
    equal(digest((root/SPEC).read_bytes()),SPEC_SHA);raw=(root/FIXTURE).read_bytes();equal(digest(raw),FIXTURE_SHA);ansible=raw.decode()
    out=[]
    def add(label,file,content,patterns,current,target,package,datasource,marker,*,name_template=None,source_template=True,ambiguous=False):
        manager=dict(customType='regex',managerFilePatterns=[file],matchStringsStrategy='combination',matchStrings=patterns,versioningTemplate='docker'if datasource=='docker'else'semver')
        if source_template:manager['datasourceTemplate']=datasource
        if name_template is not None:manager['depNameTemplate']=name_template
        expected=content
        if not ambiguous and current!=target:
            require(content.count(marker)==1 and marker.count(current)==1)
            expected=content.replace(marker,marker.replace(current,target),1)
        out.append(dict(label=label,file=file,content=content,manager=manager,current=current,target=target,package=package,datasource=datasource,marker=marker,expected_after=expected,ambiguous=ambiguous))
    name=r'prometheus_image:\s*"(?<depName>.*)"\s*//'
    version=r'prometheus_version:\s*"(?<currentValue>.*)"\s*//'
    marker='prometheus_version: "v2.21.0" //'
    add('upstream-ansible-direct','ansible.yml',ansible,[name,version],'v2.21.0','v2.21.1','prom/prometheus','docker',marker)
    add('upstream-ansible-version-first','ansible.yml',ansible,[version,name],'v2.21.0','v2.21.1','prom/prometheus','docker',marker)
    registry=r'prometheus_registry:\s*"(?<registry>.*)"\s*//'
    repository=r'prometheus_repository:\s*"(?<repository>.*)"\s*//'
    # Only the three present, necessary captures. The upstream fourth
    # optional tag pattern is outside the unique per-pattern native scope.
    add('upstream-ansible-name-template','ansible.yml',ansible,[registry,repository,version],'v2.21.0','v2.21.1','docker.io/prom/prometheus','docker',marker,name_template='{{{ registry }}}/{{{ repository }}}')
    text='header 1.2.3\r\nSOURCE=npm\r\nNAME=tool\r\nVERSION=1.2.3\r\nfooter\r\n'
    add('ordinary-npm-three-captures','tools.env',text,[r'SOURCE=(?<datasource>[a-z]+)',r'NAME=(?<depName>[a-z]+)',r'VERSION=(?<currentValue>[0-9.]+)'],'1.2.3','1.2.4','tool','npm','VERSION=1.2.3',source_template=False)
    text='VERSION=1.2.3\nSCOPE=demo\nNAME=tool\n# Other literal 1.2.3\n'
    add('ordinary-npm-template-version-first','tools.env',text,[r'VERSION=(?<currentValue>[0-9.]+)',r'SCOPE=(?<scope>[a-z]+)',r'NAME=(?<tool>[a-z]+)'],'1.2.3','1.2.4','@demo/tool','npm','VERSION=1.2.3',name_template='@{{scope}}/{{{ tool }}}')
    text='PACKAGE=tool\nVERSION=1.2.4\n'
    add('ordinary-current-head','tools.env',text,[r'PACKAGE=(?<packageName>[a-z]+)',r'VERSION=(?<currentValue>[0-9.]+)'],'1.2.4','1.2.4','tool','npm','VERSION=1.2.4')
    # The exact upstream multiple-current example uses last-wins. Observe
    # extraction only, and hold rather than editing this ambiguous source.
    add('source-last-wins-held','ansible.yml',ansible,[r'.*_image:\s*"(?<depName>.*)"\s*//',r'.*_version:\s*"(?<currentValue>.*)"\s*//'],'0.12.0','0.12.0','prom/prometheus','docker','someother_version: "0.12.0" //',ambiguous=True)
    return out


PROBE=r'''
import {readFileSync,writeFileSync} from 'node:fs';
import {mock} from 'node:test';
import {Settings} from 'luxon';
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig,applyDatasourceDefaultConfig,mergeChildConfig} from './lib/config/index.ts';
import {getDatasourceFor,getDefaultVersioning} from './lib/modules/datasource/common.ts';
import {NpmDatasource} from './lib/modules/datasource/npm/index.ts';
import {extractPackageFile} from './lib/modules/manager/custom/regex/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
const {now,cases}=JSON.parse(readFileSync(0,'utf8'));const manager='regex';
Settings.defaultZone='utc';Settings.now=()=>now*1000;mock.timers.enable({apis:['Date'],now:now*1000});
await init();GlobalConfig.set({localDir:process.env.HOME});
const docker=getDatasourceFor('docker');let callCount=0,digestCalls=0,active=null;const rows=[];
const oldNpm=NpmDatasource.prototype.getReleases,oldDocker=docker.getReleases,oldDigest=docker.getDigest;
const catalog=(ds)=>(async cfg=>{
 if(!active||ds!==active.datasource||cfg.packageName!==active.package||active.ambiguous)throw Error('unexpected fixed lookup '+ds+' '+cfg.packageName);
 callCount++;
 const versions=[...new Set([active.current,active.target])];
 return {releases:versions.map(version=>({version,releaseTimestamp:'2024-09-24T00:00:00.000Z'}))};
});
NpmDatasource.prototype.getReleases=catalog('npm');docker.getReleases=catalog('docker');
docker.getDigest=async()=>{digestCalls++;throw Error('unexpected digest lookup');};
async function extract(c,content){
 const extracted=await extractPackageFile(content,c.file,c.manager);
 if(extracted?.deps.length!==1)throw Error('unexpected ordinary extract '+c.label);
 const {deps,...settings}=extracted;const [dep]=deps;normalizeDepNames(dep);
 if(dep.depName!==c.package||dep.packageName!==c.package||dep.datasource!==c.datasource||dep.currentDigest||dep.skipReason||!dep.replaceString||!content.includes(dep.replaceString))throw Error('unexpected source identity '+c.label+' '+JSON.stringify(dep));
 return {dep,settings};
}
async function lookup(c,content){
 reset();const before=callCount;const {dep,settings}=await extract(c,content);
 const cfg=applyDatasourceDefaultConfig(mergeChildConfig(getManagerConfig(getConfig(),manager),{...settings,...dep,manager,packageFile:c.file}));
 cfg.versioning??=getDefaultVersioning(c.datasource);
 const {val,err}=(await lookupUpdates(cfg)).unwrap();
 if(err||!val||val.skipReason||val.warnings.length||callCount!==before+1||digestCalls||val.updates.some(u=>u.newDigest||u.isPinDigest))throw Error('incomplete fixed ordinary lookup '+c.label);
 const updates=val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType,pending:u.pendingChecks??false,lockOnly:u.isLockfileUpdate??false}));
 const ready=val.updates.filter(u=>!u.pendingChecks&&!u.isLockfileUpdate&&u.newValue!==dep.currentValue);
 return {cfg,ready,observation:{name:dep.depName,datasource:dep.datasource,current:dep.currentValue,replaceString:dep.replaceString,lookupCurrent:val.currentVersion,updates}};
}
try{
 for(const c of cases){active=c;
  if(c.ambiguous){const {dep}=await extract(c,c.content);rows.push({label:c.label,held:true,sourceExtraction:{name:dep.depName,datasource:dep.datasource,current:dep.currentValue,replaceString:dep.replaceString}});continue;}
  const path=process.env.HOME+'/'+c.file;writeFileSync(path,c.content);
  const first=await lookup(c,c.content);let after=c.content;
  if(first.ready.length>1)throw Error('multiple ready changes '+c.label);
  if(first.ready.length){const [u]=first.ready;after=await doAutoReplace({...first.cfg,...u,depIndex:0},c.content,false);if(typeof after!=='string'||after===c.content)throw Error('source literal update missing '+c.label);}
  if(readFileSync(path,'utf8')!==after)throw Error('scratch content differs '+c.label);
  const fresh=await lookup(c,after);if(fresh.ready.length)throw Error('fresh plan still ready '+c.label);
  rows.push({label:c.label,held:false,first:first.observation,after,fresh:fresh.observation});
 }
}finally{NpmDatasource.prototype.getReleases=oldNpm;docker.getReleases=oldDocker;docker.getDigest=oldDigest;}
console.log(JSON.stringify({rows,callCount,digestCalls}));
'''


def expected(root):
    verify(root);inputs=cases(root)
    with TemporaryDirectory()as dirname:
        work=Path(dirname)
        p=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={work}',f'--allow-fs-write={work}','--input-type=module','-e',PROBE],cwd=root,input=json.dumps(dict(now=NOW,cases=inputs)).encode(),env=dict(PATH=os.environ['PATH'],HOME=dirname,LOG_LEVEL='fatal',RENOVATE_X_IGNORE_RE2='true',TZ='UTC'),capture_output=True,timeout=180)
        if p.returncode:raise ValueError('fixed combination source failed: '+p.stderr.decode(errors='replace')[-2500:])
    source=json.loads(p.stdout);equal(source['callCount'],12);equal(source['digestCalls'],0);changed=0
    for c,row in zip(inputs,source['rows'],strict=True):
        equal(c['label'],row['label']);equal(c['ambiguous'],row['held'])
        if c['ambiguous']:
            dep=row['sourceExtraction'];equal([dep['name'],dep['datasource'],dep['current']],[c['package'],c['datasource'],c['current']]);require(c['marker']in dep['replaceString']);continue
        first=row['first'];fresh=row['fresh'];equal([first['name'],first['datasource'],first['current']],[c['package'],c['datasource'],c['current']]);equal([fresh['name'],fresh['datasource'],fresh['current']],[c['package'],c['datasource'],c['target']])
        require(c['marker']in first['replaceString']);equal(row['after'],c['expected_after'])
        ready=[u for u in first['updates']if not u['pending']and not u['lockOnly']and u['value']!=first['current']]
        equal([u['value']for u in ready],[c['target']]if c['target']!=c['current']else[])
        require(not any(not u['pending']and not u['lockOnly']and u['value']!=fresh['current']for u in fresh['updates']));changed+=int(row['after']!=c['content'])
    equal(changed,5)
    return dict(schema=1,revision=REVISION,spec_sha256=SPEC_SHA,fixture_sha256=FIXTURE_SHA,fixed_now=NOW,synthetic_releases=True,inputs=inputs,source=source,changed=changed,held=1,actual_registry_verified=False,external_operations=0)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference-root',type=Path,required=True)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--output',type=Path);mode.add_argument('--verify',type=Path)
    a=p.parse_args();r=expected(a.reference_root.resolve());raw=(json.dumps(r,ensure_ascii=False,sort_keys=True,indent=2)+'\n').encode()
    if a.verify:require(a.verify.read_bytes()==raw)
    else:
        with a.output.open('xb')as stream:stream.write(raw)
    print(json.dumps(dict(sha256=digest(raw),source_cases=7,lookups=12,changed=5,held=1,external_operations=0)))


if __name__=='__main__':main()
