#!/usr/bin/env python3
"""Actual pinned Conan extractor, datasource and lookup for finite review scope.
No live registry transport, solver, package scripts or Git operations.
"""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from compare import REVISION, load, require
from groups_oracle import verify
from conan_identity_reference import expected as identity_expected, capture as identity_capture

BASE='2'*40
NOW=1798711200
DEFAULT='https://center2.conan.io/'
PRIVATE='https://conan.invalid/fixture/'
CENTER='https://api.github.com/repos/conan-io/conan-center-index/contents/recipes/widget/config.yml'
ACCEPT='application/vnd.github.v3.raw'
PROBE=r'''
import {readFileSync} from 'node:fs';
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig} from './lib/config/index.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {ConanDatasource} from './lib/modules/datasource/conan/index.ts';
import {extractPackageFile} from './lib/modules/manager/conan/extract.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
import {reset} from './lib/util/cache/memory/index.ts';
await init();GlobalConfig.set({localDir:process.env.HOME});
const scenarios=JSON.parse(readFileSync(0,'utf8')),reports=[];
for(const c of scenarios){
 reset();const dep=extractPackageFile(c.manifest)?.deps[0];if(!dep)throw Error('missing input dependency');
 normalizeDepNames(dep);let route=[],keys=[];
 const ds=new ConanDatasource();
 ds.cached=async(options,callback)=>{keys.push(options.key);return await callback({});};
 ds.githubHttp.getText=async(url,options)=>{route.push([url,options.method,options.headers?.accept??null]);if(url!==c.endpoint)throw Error('wrong YAML endpoint');return {body:c.response,headers:{}};};
 ds.http.requestJsonUnsafe=async(method,options)=>{route.push([options.url,method,null]);if(options.url!==c.endpoint)throw Error('wrong JSON endpoint');return {body:JSON.parse(c.response),headers:{}};};
 const result=await ds.getReleases({packageName:dep.packageName,registryUrl:c.registry});
 let calls=0;getDatasourceFor('conan').getReleases=async()=>{calls++;return result;};
 const config={...getManagerConfig(getConfig(),'conan'),...dep,manager:'conan',packageFile:'conanfile.txt',registryUrls:[c.registry],pinDigests:false};
 const {err,val}=(await lookupUpdates(config)).unwrap();
 if(err||!val||!result||calls!==1||route.length!==1||keys.length!==1)throw Error('invalid Conan lookup');
 let updates=[];
 for(const u of val.updates){
   const upgrade={...config,...u,depIndex:0};
   const next=await doAutoReplace(upgrade,c.manifest,false);
   if(typeof next!=='string')throw Error('invalid replacement');
   const current=extractPackageFile(next)?.deps[0];
   updates.push([u.newVersion,u.newValue,u.updateType,current.replaceString,next]);
 }
 reports.push({dep:[dep.depName,dep.packageName,dep.currentValue,dep.replaceString],releases:result.releases.map(r=>r.version),route,keys,current:val.currentVersion??null,warnings:val.warnings.length,skip:val.skipReason??null,updates});
}
console.log(JSON.stringify({reports}));
'''

def yaml(labels):
    return 'versions:\n'+''.join(f'  "{v}":\n    folder: all\n' for v in labels)

def search(name_rows):
    return json.dumps({'results':name_rows},separators=(',',':'))

def case(declaration, registry, vals, *, name, ignored=0, label_order=None, manifest=None):
    namepart,tail=declaration.split('/',1);require(namepart=='widget')
    current,_,channel=tail.partition('@');channel=channel or '_/_';channel=channel if '/' in channel else channel+'/_'
    lookup=f'{namepart}/{current}@{channel}'
    center=registry.rstrip('/')==DEFAULT.rstrip('/')
    if manifest is None:manifest=f'[requires]\n{declaration}\n'
    response=yaml(vals) if center else search(vals)
    labels=vals if center else [r.split('/',1)[1].split('@')[0] for r in vals if r.split('@')[1]==channel]
    return dict(name=name,declaration=declaration,manifest=manifest,registry=registry,endpoint=CENTER if center else registry.rstrip('/')+'/v2/conans/search?q=widget',accept=ACCEPT if center else None,response=response,lookup=lookup,current=current,channel=channel,labels=labels,ignored=ignored,format='center_yaml' if center else 'private_search_json')

def cases():
    yield case('widget/1.2.3',DEFAULT,['1.2.3','1.2.4','1.4.0','2.0.0','3.1.0'],name='center-full')
    yield case('widget/1.2.3@_/_',DEFAULT.rstrip('/'),['1.2.2','1.2.3','1.2.4'],name='center-no-slash')
    yield case('widget/1.2.3',DEFAULT,['1.4.0','2.0.0'],name='center-current-absent')
    yield case('widget/1.2.3',DEFAULT,['1.1.0','1.2.3'],name='center-no-upgrade')
    shared=['widget/1.2.3@_/_','widget/1.2.4@_/_','widget/2.0.0@_/_','widget/1.2.3@alice/_','widget/1.5.0@alice/_','widget/3.0.0@alice/_','widget/1.2.3@alice/stable','widget/1.4.0@alice/stable','widget/2.0.0@alice/stable','widget/99.0.0@alice/testing']
    yield case('widget/1.2.3',PRIVATE,shared,name='private-default',ignored=7)
    yield case('widget/1.2.3@alice',PRIVATE,shared,name='private-user-only',ignored=7)
    yield case('widget/1.2.3@alice/stable',PRIVATE.rstrip('/'),shared,name='private-stable',ignored=7,manifest='# keep\r\n[requires]\r\n  widget/1.2.3@alice/stable  \r\n')
    yield case('widget/1.2.4@_/_',PRIVATE,shared,name='private-other-current',ignored=7)
    yield case('widget/1.2.3',DEFAULT,['1.2.3','1.2.4','501.0.0','502.0.0'],name='center-major-limit')

def sha(v):return hashlib.sha256(v.encode() if isinstance(v,str) else v).hexdigest()
def packed(v):return json.dumps(v,separators=(',',':'),ensure_ascii=False,sort_keys=True)
def bind(c):
    files={'conanfile.txt':c['manifest'],'README.md':'inert\n'}
    o=dict(base=BASE,package_name=c['lookup'],registry=c['registry'],endpoint=c['endpoint'],accept=c['accept'],status=200,observed_at=NOW-50,body=c['response'],sha256=sha(c['response']))
    t=dict(base=BASE,file='conanfile.txt',package_name=c['lookup'],registry=c['registry'],files_sha256=sha(packed(files)),observation_sha256=obs_hash(o),now=NOW,max_response_age_seconds=50,minimum_release_age_seconds=0,minimum_release_age_buffer_seconds=100,timestamp_required=False)
    return dict(schema=1,base=BASE,file='conanfile.txt',files=files,observation=o,trusted=t)
def obs_hash(o):return sha(packed([o[k] for k in ('base','package_name','registry','endpoint','accept','status','observed_at','sha256')]))
def rebind(r):r['observation']['sha256']=sha(r['observation']['body']);r['trusted']['observation_sha256']=obs_hash(r['observation']);r['trusted']['files_sha256']=sha(packed(r['files']));return r

def capture(root, cs):
    verify(root)
    with TemporaryDirectory() as home:
        p=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={home}',f'--allow-fs-write={home}','--input-type=module','-e',PROBE],cwd=root,env={'PATH':os.environ['PATH'],'HOME':home,'LOG_LEVEL':'fatal','RENOVATE_X_IGNORE_RE2':'true'},input=packed(cs).encode(),capture_output=True,check=True,timeout=120)
    return load(p.stdout)['reports']

def ver(x):return tuple(map(int,x.split('.')))
def expected(c):
    current=ver(c['current']); labels=sorted(c['labels'],key=ver)
    winners={}
    present=c['current'] in c['labels']
    for label in labels if present else []:
        v=ver(label)
        if v>current and v[0]-current[0]<=500:winners[v[0]!=current[0]]=label
    changes=[]
    for label in winners.values():
        v=ver(label);kind='major' if v[0]!=current[0] else ('minor' if v[1]!=current[1] else 'patch')
        new=c['declaration'].replace(c['current'],label,1)
        changes.append([label,label,kind,new,c['manifest'].replace(c['declaration'],new,1)])
    return dict(dep=['widget',c['lookup'],c['current'],c['declaration']],releases=sorted(labels),route=[[c['endpoint'],'get',c['accept']]],keys=['getReleases:'+c['registry']+':'+c['lookup']],current=c['current'] if present else None,warnings=0,skip=None if present else 'invalid-value',updates=sorted(changes))

def source(root,cs):
    rows=capture(root,cs);require(len(rows)==len(cs))
    for c,row in zip(cs,rows):
        row['releases']=sorted(row['releases']);row['updates']=sorted(row['updates']);require(row==expected(c))
    return rows

def invoke(binary,req,ok=True):
    p=subprocess.run([binary,'inspect-conan-registry'],env={},input=packed(req).encode(),capture_output=True,timeout=30)
    if not ok:require(p.returncode==1 and not p.stdout and p.stderr==b'renovo: invalid reviewed Conan registry metadata\n');return None
    require(p.returncode==0 and not p.stderr);return load(p.stdout)

def native(binary,cs,rows):
    edits=0
    for c,row in zip(cs,rows):
        req=bind(c);out=invoke(binary,req)
        require([out['dep_name'],out['package_name'],out['current_value'],out['replace_string']]==row['dep'])
        require(out['registry']==c['registry'] and out['endpoint']==c['endpoint'] and out['accept']==c['accept'] and out['cache_key']==row['keys'][0] and out['user_channel']==c['channel'] and out['response_format']==c['format'])
        require(out['current_release_present']==(c['current'] in c['labels']) and out['ignored_other_channels']==c['ignored'] and out['response_fresh'] and out['projection_complete']==(c['current'] in c['labels']))
        require(out['files_sha256']==req['trusted']['files_sha256'] and out['observation_sha256']==req['trusted']['observation_sha256'] and out['response_sha256']==req['observation']['sha256'] and out['effective_minimum_release_age_seconds']==0)
        require(not any(out[k] for k in ('full_config_supported','artifact_complete','executable')))
        require([(r['version'],r['status']) for r in out['rows']]==[(l,'missing_current_release' if c['current'] not in c['labels'] else ('major_increment_limit' if ver(l)[0]-ver(c['current'])[0]>500 else ('eligible' if ver(l)>ver(c['current']) else 'not_upgrade'))) for l in sorted(c['labels'],key=ver)])
        require(sorted([x['version'],x['version'],x['update_type'],x['replacement'],x['manifest']] for x in out['candidates'])==row['updates'])
        require(all(x['manifest_sha256']==sha(x['manifest']) for x in out['candidates']));edits+=len(out['candidates'])
    base=bind(cs[0]);stale=copy.deepcopy(base);stale['trusted']['max_response_age_seconds']=49
    out=invoke(binary,stale);require(not out['response_fresh'] and not out['projection_complete'] and not out['candidates'] and all(r['status']=='stale_observation' for r in out['rows']))
    age=copy.deepcopy(base);age['trusted']['minimum_release_age_seconds']=1
    out=invoke(binary,age);require(out['response_fresh'] and not out['projection_complete'] and not out['candidates'] and out['effective_minimum_release_age_seconds']==101 and any(r['status']=='missing_timestamp' for r in out['rows']))
    required=copy.deepcopy(base);required['trusted']['timestamp_required']=True
    out=invoke(binary,required);require(not out['projection_complete'] and not out['candidates'])
    negatives=[]
    def neg(fn,r=base,refresh=True):
        x=copy.deepcopy(r);fn(x);negatives.append(rebind(x) if refresh else x)
    for path in ('conan.lock','nested/conanfile.py','CONANFILE.TXT','nested/remotes.json','.conan2/prefs','Readme.md','a/child'):
        def update(x,path=path):
            x['files'][path]='inert'
            if path=='a/child':x['files']['a']='collision'
        neg(update)
    for content in ('[requires]\nwidget/1.2.3#abcd\n','[requires]\nwidget/[>=1.2.3]\n','[requires]\nwidget/1.2.3\nother/1.0.0\n','[build_requires]\nwidget/1.2.3\n','[requires]\nwidget/01.2.3\n','[requires]\nwidget/1.2.3@alice\n'):
        neg(lambda x,content=content:x['files'].update({'conanfile.txt':content}))
    for material in ('versions:\n  "1.2.3":\n    folder: all\n  "1.2.3":\n    folder: all\n','versions:\n  &x 1.2.3:\n    folder: all\n','versions:\n  "1.2.3":\n    folder: all\n    unknown: row\n','versions:\n  "1.2.3-rc.1":\n    folder: all\n'):
        neg(lambda x,material=material:x['observation'].update(body=material))
    for obs in ({'package_name':'widget/1.2.4@_/_'},{'registry':DEFAULT.rstrip('/')},{'endpoint':CENTER+'/extra'},{'accept':None},{'status':301},{'observed_at':NOW+1},{'base':'3'*40}):neg(lambda x,obs=obs:x['observation'].update(obs))
    neg(lambda x:x['trusted'].update(observation_sha256='0'*64),refresh=False)
    neg(lambda x:x['files'].update({'README.md':'changed'}),refresh=False)
    neg(lambda x:x['observation'].update(body='different'),refresh=False)
    neg(lambda x:x['trusted'].update(minimum_release_age_seconds=2**64-1,minimum_release_age_buffer_seconds=1))
    priv=bind(cs[6])
    for vals in (['other/9.0.0@alice/stable'],['widget/2.0.0'],['widget/2.0.0@alice/testing'],['widget/2.0.0@alice/stable','widget/2.0.0@alice/stable']):neg(lambda x,vals=vals:x['observation'].update(body=search(vals)),r=priv)
    neg(lambda x:x['observation'].update(body='{"results":["widget/2.0.0@alice/stable"],"results":["widget/3.0.0@alice/stable"]}'),r=priv)
    for registry in ('http://conan.invalid/','https://name@conan.invalid/','https://conan.invalid/../fixture/','https://conan.invalid/artifactory/api/conan/x/'):
        def update(x,registry=registry):x['trusted']['registry']=registry;x['observation']['registry']=registry;x['observation']['endpoint']=registry.rstrip('/')+'/v2/conans/search?q=widget'
        neg(update,r=priv)
    for r in negatives:invoke(binary,r,False)
    return dict(native_profiles=len(cs),native_exact_previews=edits,negative_controls=len(negatives),age_freshness_controls=3)

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('--binary',type=Path);p.add_argument('--capture',type=Path);a=p.parse_args()
    try:
        root=a.root.resolve(strict=True);cs=list(cases());require(identity_capture(root)==identity_expected())
        rows=source(root,cs)
        fixed=Path(__file__).resolve().parents[1]/'fixtures/conan-registry-review-reference.json'
        require(sha(fixed.read_bytes())=='e564141ab0f7756ffb0f010a127c9a710ba625ebde8b504da1c7b9133d0a716b' and (packed(rows)+'\n').encode()==fixed.read_bytes())
        if a.capture:a.capture.write_text(packed(rows)+'\n')
        result=dict(revision=REVISION,identity_source_cases=7,source_route_digest_controls=13,source_profiles=len(cs),source_release_rows=sum(len(r['releases']) for r in rows),source_previews=sum(len(r['updates']) for r in rows))
        if a.binary:result.update(native(a.binary.resolve(strict=True),cs,rows))
        print(packed(result))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):p.exit(1,'Fixed Conan registry review comparison failed\n')
if __name__=='__main__':main()
