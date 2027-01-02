"""Fixed ordinary JSONata JSONC catalog: source extract/lookup/edit/fresh.

Only literal direct selectors/named projections are evaluated on inert
JSONC catalogs with double-quoted fields, comments and trailing commas.
Synthetic npm releases are in memory. No registry, arbitrary expression,
worker, workflow, package execution, Git, PR or external operation.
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

SPECS={
 'lib/util/common.ts':'ca807c7f511fe9c34d938010847a2e687e32a494a6a9e62781780c7dbaeac0a1',
 'lib/util/common.spec.ts':'161551d5677408cf7ae7daec6f666db68d4b8b525d2b1201c117a1011dee7547',
 'lib/modules/manager/custom/jsonata/index.spec.ts':'246d914cf7923e71e46b94361f4bbb2bc1f462a5d712f19c5d1774c53c1822a9',
 'lib/workers/repository/update/branch/auto-replace.spec.ts':'5e9b4f720e380fd0cd20e47ab08a8d3adea5e834d1071156f2a8ab1ff9b0fa95',
}
NOW=1727740800;FILE='tools.jsonc'


def digest(raw):return hashlib.sha256(raw).hexdigest()


def cases():
    out=[]
    def add(label,selector,content,*,package=None,current=None,target=None,marker=None,category='ordinary'):
        manager=dict(customType='jsonata',fileFormat='json',managerFilePatterns=[FILE],matchStrings=[selector])
        after=content
        if category=='ordinary' and current!=target:
            require(content.count(marker)==1 and marker.count(current)==1);after=content.replace(marker,marker.replace(current,target),1)
        out.append(dict(label=label,file=FILE,manager=manager,content=content,package=package,current=current,target=target,expected_after=after,category=category))
    add('line-comment-root','$','// keep 1.2.3\n{"depName":"alpha","datasource":"npm","currentValue":"1.2.3",}\n',package='alpha',current='1.2.3',target='1.2.4',marker='"currentValue":"1.2.3"')
    add('block-comment-direct','tools','{"note":"literal /* not comment */ 1.2.3", /* keep é 1.2.3 */ "tools":[{"packageName":"alpha","datasource":"npm","currentValue":"1.2.3"},],}',package='alpha',current='1.2.3',target='1.2.4',marker='"currentValue":"1.2.3"')
    add('projected-crlf','tools.packages.{"depName":name,"currentValue":pin.version,"datasource":"npm"}','{\r\n  "note":"1.2.3",\r\n  "tools":{"packages":[{"name":"widget","pin":{"version":"1.2.3",},},],}, // retain\r\n}\r\n',package='widget',current='1.2.3',target='1.2.4',marker='"version":"1.2.3"')
    add('indexed-terminal','$.tools[1]','{"tools":[{"depName":"other","datasource":"npm","currentValue":"2.3.4"},/* separator */{"depName":"beta","datasource":"npm","currentValue":"2.3.4",},],}\n',package='beta',current='2.3.4',target='2.3.5',marker='"currentValue":"2.3.4",')
    add('head-unchanged','tools','{"tools":{"depName":"alpha","datasource":"npm","currentValue":"1.2.3",}, // no change\n}',package='alpha',current='1.2.3',target='1.2.3')
    add('missing-path','tools.pins','{ /* absent */ "note":"unrelated",}',category='empty')
    return out


PROBE=r'''
import {readFileSync,writeFileSync} from 'node:fs';
import {mock} from 'node:test';
import {Settings} from 'luxon';
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig,applyDatasourceDefaultConfig,mergeChildConfig} from './lib/config/index.ts';
import {getDefaultVersioning} from './lib/modules/datasource/common.ts';
import {NpmDatasource} from './lib/modules/datasource/npm/index.ts';
import {extractPackageFile} from './lib/modules/manager/custom/jsonata/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
const {now,cases}=JSON.parse(readFileSync(0,'utf8'));const manager='jsonata';
Settings.defaultZone='utc';Settings.now=()=>now*1000;mock.timers.enable({apis:['Date'],now:now*1000});
await init();GlobalConfig.set({localDir:process.env.HOME});
const old=NpmDatasource.prototype.getReleases;let active=null,callCount=0;const rows=[];
NpmDatasource.prototype.getReleases=async cfg=>{
 if(!active||active.category!=='ordinary'||cfg.packageName!==active.package)throw Error('unexpected fixed npm lookup '+cfg.packageName);
 callCount++;
 return {releases:[...new Set([active.current,active.target])].map(version=>({version,releaseTimestamp:'2024-09-24T00:00:00.000Z'}))};
};
const describe=(dep)=>({name:dep.depName,datasource:dep.datasource,current:dep.currentValue,replaceString:dep.replaceString??null});
async function extract(c,content){
 const extracted=await extractPackageFile(content,c.file,c.manager);const deps=extracted?.deps??[];
 for(const dep of deps){normalizeDepNames(dep);if(dep.datasource!=='npm'||dep.currentDigest||dep.skipReason||dep.replaceString!==undefined)throw Error('nonordinary JSONata literal '+c.label);}
 return {deps,settings:extracted?Object.fromEntries(Object.entries(extracted).filter(([k])=>k!=='deps')):{}};
}
async function lookup(c,content){
 reset();const before=callCount;const {deps,settings}=await extract(c,content);
 if(deps.length!==1||deps[0].depName!==c.package||deps[0].packageName!==c.package)throw Error('unexpected selected position '+c.label);
 const [dep]=deps;const cfg=applyDatasourceDefaultConfig(mergeChildConfig(getManagerConfig(getConfig(),manager),{...settings,...dep,manager,packageFile:c.file}));
 cfg.versioning??=getDefaultVersioning(dep.datasource);
 const {val,err}=(await lookupUpdates(cfg)).unwrap();
 if(err||!val||val.skipReason||val.warnings.length||callCount!==before+1||val.updates.some(u=>u.newDigest||u.isPinDigest))throw Error('incomplete fixed ordinary lookup '+c.label);
 const updates=val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType,pending:u.pendingChecks??false,lockOnly:u.isLockfileUpdate??false}));
 const ready=val.updates.filter(u=>!u.pendingChecks&&!u.isLockfileUpdate&&u.newValue!==dep.currentValue);
 return {cfg,ready,observation:{...describe(dep),lookupCurrent:val.currentVersion,updates}};
}
try{
 for(const c of cases){active=c;
  if(c.category!=='ordinary'){
   const {deps}=await extract(c,c.content);rows.push({label:c.label,category:c.category,sourceExtraction:deps.map(describe)});continue;
  }
  const path=process.env.HOME+'/'+c.file;writeFileSync(path,c.content);
  const first=await lookup(c,c.content);let after=c.content;
  if(first.ready.length>1)throw Error('multiple ready changes '+c.label);
  if(first.ready.length){const [u]=first.ready;after=await doAutoReplace({...first.cfg,...u,depIndex:0},c.content,false);if(typeof after!=='string'||after===c.content)throw Error('source literal update missing '+c.label);}
  if(readFileSync(path,'utf8')!==after)throw Error('scratch content differs '+c.label);
  const fresh=await lookup(c,after);if(fresh.ready.length)throw Error('fresh plan still ready '+c.label);
  rows.push({label:c.label,category:c.category,first:first.observation,after,fresh:fresh.observation});
 }
}finally{NpmDatasource.prototype.getReleases=old;}
console.log(JSON.stringify({rows,callCount}));
'''


def expected(root):
    verify(root)
    for path,sha in SPECS.items():equal(digest((root/path).read_bytes()),sha)
    inputs=cases()
    with TemporaryDirectory()as dirname:
        work=Path(dirname);p=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={work}',f'--allow-fs-write={work}','--input-type=module','-e',PROBE],cwd=root,input=json.dumps(dict(now=NOW,cases=inputs)).encode(),env=dict(PATH=os.environ['PATH'],HOME=dirname,LOG_LEVEL='fatal',RENOVATE_X_IGNORE_RE2='true',TZ='UTC'),capture_output=True,timeout=180)
        if p.returncode:raise ValueError('fixed JSONata JSONC source failed: '+p.stderr.decode(errors='replace')[-2500:])
    source=json.loads(p.stdout);equal(source['callCount'],10);changed=empty=0
    for c,row in zip(inputs,source['rows'],strict=True):
        equal(c['label'],row['label']);equal(c['category'],row['category'])
        if c['category']=='empty':equal(row['sourceExtraction'],[]);empty+=1;continue
        first=row['first'];fresh=row['fresh'];equal([first['name'],first['datasource'],first['current'],first['replaceString']],[c['package'],'npm',c['current'],None]);equal([fresh['name'],fresh['datasource'],fresh['current'],fresh['replaceString']],[c['package'],'npm',c['target'],None]);equal(row['after'],c['expected_after'])
        ready=[u for u in first['updates']if not u['pending']and not u['lockOnly']and u['value']!=first['current']]
        equal([u['value']for u in ready],[c['target']]if c['target']!=c['current']else[])
        require(not any(not u['pending']and not u['lockOnly']and u['value']!=fresh['current']for u in fresh['updates']));changed+=int(row['after']!=c['content'])
    equal((changed,empty),(4,1))
    return dict(schema=1,revision=REVISION,specs=SPECS,fixed_now=NOW,synthetic_releases=True,inputs=inputs,source=source,changed=changed,empty=empty,actual_registry_verified=False,external_operations=0)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference-root',type=Path,required=True)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--output',type=Path);mode.add_argument('--verify',type=Path)
    a=p.parse_args();r=expected(a.reference_root.resolve());raw=(json.dumps(r,ensure_ascii=False,sort_keys=True,indent=2)+'\n').encode()
    if a.verify:require(a.verify.read_bytes()==raw)
    else:
        with a.output.open('xb')as stream:stream.write(raw)
    print(json.dumps(dict(sha256=digest(raw),source_cases=6,lookups=10,changed=4,empty=1,external_operations=0)))


if __name__=='__main__':main()
