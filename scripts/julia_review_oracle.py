#!/usr/bin/env python3
"""Fixed Julia General metadata, deprecation, age and exact replacement replay."""
import argparse
from copy import deepcopy
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from compare import REVISION, load, require
from groups_oracle import verify

NOW=1798761600
BASE="1"*40
UUID="12345678-9abc-4000-8000-123456789abc"
PACKAGE="Fixture="+UUID
ROOT="https://juliaregistries.github.io/GeneralMetadata.jl/api/Fixture"
PROBE=r"""
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {JuliaDatasource} from './lib/modules/datasource/julia/index.ts';
import {Http} from './lib/util/http/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {extractPackageFile} from './lib/modules/manager/julia/extract.ts';
import {api as julia} from './lib/modules/versioning/julia/index.ts';
import {filterVersions} from './lib/workers/repository/process/lookup/filter.ts';
import {checkMinimumReleaseAge} from './lib/util/minimum-release-age.ts';
await init();GlobalConfig.set({localDir:process.env.HOME});
const input=JSON.parse(readFileSync(0,'utf8'));
mock.timers.enable({apis:['Date'],now:input.now*1000});
const tests=[];
for(const item of input.cases){
 reset();const req=item.request;const t=req.trusted;
 const {deps}=(await extractPackageFile(req.files[req.file],req.file));
 const [dep]=deps;const current=dep.currentValue.slice(1).trim();
 const observed=new Set();let unexpected=0;
 Http.prototype.getJson=async(url,opts,schema)=>{
   const resp=url===req.info.endpoint?req.info:url===req.versions.endpoint?req.versions:null;
   if(!resp){unexpected++;throw Error('unexpected Julia General route');}
   observed.add(url);return {body:schema.parse(JSON.parse(resp.body))};
 };
 const releases=await new JuliaDatasource().getReleases({packageName:dep.packageName,registryUrl:'General'});
 if(unexpected||observed.size!==2)throw Error('incomplete fixed Julia source roster');
 const rows=releases?.releases??[];
 const filtered=filterVersions({ignoreUnstable:true,ignoreDeprecated:t.ignore_deprecated},current,current,rows,julia);
 const policy={minimumReleaseAge:t.minimum_release_age_seconds+' seconds',minimumReleaseAgeBuffer:t.minimum_release_age_buffer_seconds+' seconds',minimumReleaseAgeBehaviour:t.timestamp_required?'timestamp-required':'timestamp-optional'};
 const eligible=filtered.filter(row=>!checkMinimumReleaseAge(policy,row.releaseTimestamp).isPending);
 const winners=[];
 for(const predicate of [row=>julia.getMajor(row.version)===julia.getMajor(current),row=>julia.getMajor(row.version)!==julia.getMajor(current)]){
   const best=eligible.filter(predicate).sort((a,b)=>julia.isGreaterThan(a.version,b.version)?1:julia.equals(a.version,b.version)?0:-1).at(-1);
   if(best)winners.push([best.version,julia.getNewValue({currentValue:dep.currentValue,currentVersion:current,newVersion:best.version,rangeStrategy:'widen'}),julia.getMajor(best.version)!==julia.getMajor(current)?'major':julia.getMinor(best.version)!==julia.getMinor(current)?'minor':'patch']);
 }
 tests.push({identity:[dep.depName,dep.packageName,dep.currentValue,dep.datasource,dep.depType],source:releases?.sourceUrl??null,subdir:releases?.sourceDirectory??null,
  rows:rows.map(row=>[row.version,!!row.isDeprecated,row.releaseTimestamp?Date.parse(row.releaseTimestamp)/1000:null]),
  filtered:filtered.map(row=>[row.version,checkMinimumReleaseAge(policy,row.releaseTimestamp).isPending]),winners});
}
console.log(JSON.stringify({tests}));
"""

def encoded(v):return json.dumps(v,separators=(",",":"),sort_keys=True,ensure_ascii=False)
def digest(v):return hashlib.sha256(v.encode()).hexdigest()
def stamp(seconds):return datetime.fromtimestamp(NOW-seconds,timezone.utc).isoformat().replace('+00:00','Z')
def row(seconds=None,**flags):return {**({"registered":stamp(seconds)} if seconds is not None else {}),**flags}
def reseal(q):
 for r in (q['info'],q['versions']):r['sha256']=digest(r['body'])
 q['trusted']['files_sha256']=digest(encoded(q['files']))
 q['trusted']['observations_sha256']=digest(encoded([[r[k] for k in ('package','endpoint','status','observed_at','sha256')] for r in (q['info'],q['versions'])]))
def case(label,rows,*,current="=1.2.3",ignore=True,age=90,buffer=10,required=True,info_observed=NOW,versions_observed=NOW,complete=True,file="Project.toml"):
 body=f'[deps]\nFixture="{UUID}"\n[compat]\nFixture="{current}"\njulia="1.12"\n'
 def obs(name,data,at):return dict(base=BASE,package=PACKAGE,endpoint=ROOT+'/'+name+'.json',status=200,observed_at=at,body=encoded(data))
 q=dict(schema=1,base=BASE,file=file,files={file:body,'README.md':'unchanged\n'},info=obs('info',dict(uuid=UUID.upper(),repo='https://example.invalid/source',subdir='src'),info_observed),versions=obs('versions',rows,versions_observed),trusted=dict(base=BASE,package=PACKAGE,now=NOW,max_response_age_seconds=60,minimum_release_age_seconds=age,minimum_release_age_buffer_seconds=buffer,timestamp_required=required,ignore_deprecated=ignore))
 reseal(q);return dict(label=label,request=q,complete=complete)

def cases():
 current=row(2000);old=row(101);yanked=row(100,yanked='yes');recent=row(99)
 yield case('mixed-age-deprecation',{'1.2.3':current,'1.2.4':yanked,'1.2.5':recent,'1.2.6':row(100),'1.3.0':old,'2.0.0':old})
 yield case('spaced-exact',{'1.2.3':current,'1.2.4':old,'2.0.0':old},current='= 1.2.3',file='JuliaProject.toml')
 yield case('deprecated-current',{'1.2.3':dict(current,yanked='yes'),'1.2.4':yanked})
 yield case('missing-current',{'1.2.4':yanked})
 yield case('ignore-deprecation-disabled',{'1.2.3':current,'1.2.4':yanked},ignore=False)
 yield case('empty-yank-tag',{'1.2.3':current,'1.2.4':row(100,yanked='')})
 yield case('missing-required',{'1.2.3':current,'1.2.4':row()},complete=False)
 yield case('missing-optional',{'1.2.3':current,'1.2.4':row()},required=False)
 yield case('disabled-age',{'1.2.3':current,'1.2.4':row()},age=0,buffer=100)
 yield case('fresh-boundary',{'1.2.3':current,'1.2.4':old},info_observed=NOW-60,versions_observed=NOW-60)
 yield case('stale-info',{'1.2.3':current,'1.2.4':old},info_observed=NOW-61,complete=False)
 yield case('stale-versions',{'1.2.3':current,'1.2.4':old},versions_observed=NOW-61,complete=False)
 yield case('future-observation-release',{'1.2.3':current,'1.2.4':row(30)},age=0,versions_observed=NOW-60,complete=False)
 yield case('future-release',{'1.2.3':current,'1.2.4':row(-1)},age=0,complete=False)
 yield case('no-upgrade',{'1.0.0':current,'1.2.3':current})

def capture(root,items):
 verify(root)
 with TemporaryDirectory() as home:
  p=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={home}','--input-type=module','-e',PROBE],cwd=root,env={'PATH':os.environ['PATH'],'HOME':home,'LOG_LEVEL':'fatal','RENOVATE_X_IGNORE_RE2':'true'},input=encoded(dict(now=NOW,cases=items)).encode(),capture_output=True,check=True,timeout=120)
 result=load(p.stdout);require(set(result)=={'tests'} and len(result['tests'])==len(items));return result['tests']

def invoke(binary,q,allow=True):
 proc=subprocess.run([binary,'inspect-julia-general-metadata'],input=encoded(q).encode(),capture_output=True,env={},timeout=30)
 if not allow:require(proc.returncode==1 and not proc.stdout and proc.stderr==b'renovo: invalid reviewed Julia General metadata\n');return None
 require(proc.returncode==0 and not proc.stderr);return load(proc.stdout)

def replay(binary,items,source):
 selected=rows=holds=0
 for item,ref in zip(items,source,strict=True):
  q=item['request'];r=invoke(binary,q);current=q['files'][q['file']].split('Fixture="=')[1].split('"')[0].strip()
  require(ref['identity']==['Fixture',PACKAGE,'= '+current if '"= ' in q['files'][q['file']] else '='+current,'julia','deps'])
  require(r['package_name']==PACKAGE and r['current_version']==current and r['source_url']==ref['source'] and r['source_directory']==ref['subdir'])
  require(sorted([[x['version'],x['deprecated'],x['published_at']] for x in r['rows']])==sorted(ref['rows']))
  require(r['projection_complete']==item['complete'] and not r['artifact_complete'] and not r['executable'] and not r['full_config_supported'])
  if item['complete']:
   eligible=sorted(x['version'] for x in r['rows'] if x['reviewed_eligible']);require(eligible==sorted(x[0] for x in ref['filtered'] if not x[1]))
   require([[x['version'],x['manifest_requirement'],x['update_type']] for x in r['candidates']]==ref['winners'])
   for x in r['candidates']:
    expected=q['files'][q['file']].replace('"'+r['current_value']+'"','"'+x['manifest_requirement']+'"')
    require(x['manifest']==expected and x['manifest_sha256']==digest(expected));selected+=1
  else:
   require(not r['candidates'] and not any(x['reviewed_eligible'] for x in r['rows']));holds+=1
  rows+=len(r['rows'])
 original=items[0]['request'];bad=[]
 def change(path,v,seal=True):
  q=deepcopy(original);obj=q
  for key in path[:-1]:obj=obj[key]
  obj[path[-1]]=v
  if seal:reseal(q)
  bad.append(q)
 for field,value in [('status',403),('package','Other='+UUID),('endpoint',ROOT+'/wrong.json'),('base','2'*40),('observed_at',NOW+1)]:change(['info',field],value)
 change(['info','body'],encoded({'uuid':'12345678-9abc-4000-8000-123456789abb'}));change(['info','body'],encoded({'uuid':UUID,'repo':'ssh://example.invalid/source'}));change(['info','body'],'{"uuid":"'+UUID+'","uuid":"'+UUID+'"}')
 for raw in ['{}','{"1.2.3":{},"1.2.3":{}}','{"1.2.4":{"yanked":true}}','{"01.2.4":{}}','{"1.2.4-rc.1":{}}']:change(['versions','body'],raw)
 for name in ['Manifest.toml','JuliaManifest-v1.12.toml','nested/Project.toml','project.toml','../README.md','README.md.']:
  change(['files',name],'x')
 for content in [original['files']['Project.toml'].replace('=1.2.3','1.2.3'),original['files']['Project.toml'].replace('=1.2.3','=1.2.3, 2'),original['files']['Project.toml']+'\n[workspace]\nprojects=["sub"]\n']:
  change(['files','Project.toml'],content)
 change(['trusted','observations_sha256'],'0'*64,False);change(['versions','sha256'],'0'*64,False)
 for q in bad:invoke(binary,q,False)
 return dict(profiles=len(items),release_rows=rows,exact_manifest_previews=selected,incomplete_profiles=holds,negative_controls=len(bad),differences=0)

def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('--binary',type=Path);args=p.parse_args();items=list(cases());source=capture(args.root.resolve(),items)
 result=dict(revision=REVISION,source_profiles=len(source),source_rows=sum(len(x['rows']) for x in source))
 if args.binary:result.update(replay(args.binary.resolve(),items,source))
 print(json.dumps(result,sort_keys=True))
if __name__=='__main__':main()
