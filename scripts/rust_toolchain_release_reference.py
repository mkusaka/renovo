#!/usr/bin/env python3
"""Fixed actual Rust channel extractor/datasource/versioning/lookup source oracle.
Only inert synthetic manifest URLs are provided; no rustup, registry HTTP,
actual project build, installation or external write is performed.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from compare import REVISION, load, require
from groups_oracle import verify

REGISTRY='https://static.rust-lang.org'
ENDPOINT=REGISTRY+'/manifests.txt'
BODY='\n'.join(f'static.rust-lang.org/dist/{d}/channel-rust-{v}.toml' for d,v in [
 ('2024-10-17','1.82.0'),('2024-10-19','1.82.0'),('2024-10-18','1.82.0'),
 ('2024-10-20','1.82.1'),('2024-11-01','1.83.0-beta.1'),('2024-11-05','1.83.0-beta.2'),
 ('2024-11-25','1.83.0'),('2025-01-01','1.84.0-beta.1'),('2025-01-15','1.84.0'),
 ('2025-02-01','2.0.0'),('2025-11-23','nightly'),('2025-11-24','nightly'),('2025-11-25','nightly'),
 ('2025-11-25','stable'),('2025-11-25','beta')])+'\n\n'
SOURCE=r'''
import {readFileSync} from 'node:fs';
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig} from './lib/config/index.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {RustVersionDatasource} from './lib/modules/datasource/rust-version/index.ts';
import {extractPackageFile} from './lib/modules/manager/rust-toolchain/extract.ts';
import {api as channel} from './lib/modules/versioning/rust-release-channel/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
import {reset} from './lib/util/cache/memory/index.ts';
await init();GlobalConfig.set({localDir:process.env.HOME});
const data=JSON.parse(readFileSync(0,'utf8'));const ds=new RustVersionDatasource();let routes=[],keys=[];
ds.cached=async(options,cb)=>{keys.push([options.key,options.public]);return await cb({});};
ds.http.getText=async(url)=>{routes.push(String(url));if(String(url)!==data.endpoint)throw Error('wrong source endpoint');return {body:data.body,headers:{}};};
const result=await ds.getReleases({packageName:'rust',registryUrl:data.registry});
const observed={releases:result.releases.map(r=>[r.version,r.releaseTimestamp??null]),sourceUrl:result.sourceUrl,homepage:result.homepage,changelogUrl:result.changelogUrl,routes,keys};
const profiles=[];
for(const c of data.cases){
 reset();const extracted=extractPackageFile(c.manifest,c.file);const dep=extracted?.deps[0];
 if(!dep){profiles.push({name:c.name,extracted:null,lookup:null});continue;}
 const facts={dep:[dep.depName,dep.datasource,dep.depType,dep.currentValue??null,dep.skipReason??null],scope:extracted.sharedConstraintsScope};
 if(dep.skipReason){profiles.push({name:c.name,extracted:facts,lookup:null});continue;}
 normalizeDepNames(dep);let calls=0;getDatasourceFor('rust-version').getReleases=async()=>{calls++;return result;};
 const config={...getManagerConfig(getConfig(),'rust-toolchain'),...dep,manager:'rust-toolchain',packageFile:c.file,rangeStrategy:c.strategy,ignoreUnstable:c.ignore,pinDigests:false};
 const {err,val}=(await lookupUpdates(config)).unwrap();if(err||!val||calls!==1)throw Error('unexpected rust-toolchain lookup');
 const updates=[];
 for(const u of val.updates){
   let preview=null;
   try{preview=await doAutoReplace({...config,...u,depIndex:0},c.manifest,false);}catch{preview=null;}
   updates.push([u.newVersion,u.newValue,u.updateType,u.isLockfileUpdate??false,preview]);
 }
 profiles.push({name:c.name,extracted:facts,lookup:{range:resolveRangeStrategy(config),current:val.currentVersion??null,skip:val.skipReason??null,warnings:val.warnings.length,updates}});
}
const controls=[];
for(const c of data.controls) {
 const [current,newVersion,strategy]=c;
 controls.push([current,newVersion,strategy,channel.isValid(current),channel.isVersion(current),channel.isStable(current),channel.isCompatible(newVersion,current),channel.matches(newVersion,current),channel.getMajor(current),channel.getMinor(current),channel.getPatch(current),channel.getNewValue({currentValue:current,newVersion,rangeStrategy:strategy}),Math.sign(channel.sortVersions(current,newVersion))]);
}
console.log(JSON.stringify({observed,profiles,controls}));
'''

def cases():
 def make(name,current,*,strategy='auto',ignore=True,legacy=False,body=None):
  file='rust-toolchain' if legacy else 'rust-toolchain.toml'
  if body is None:body=current+'\n' if legacy else f'[toolchain]\nchannel = "{current}"\ncomponents = ["rustfmt"]\nprofile = "minimal"\n'
  return dict(name=name,file=file,manifest=body,strategy=strategy,ignore=ignore)
 yield make('stable-exact','1.82.0')
 yield make('stable-patch','1.82.1',legacy=True)
 yield make('stable-partial','1.82')
 yield make('stable-partial-pin','1.82',strategy='pin')
 yield make('stable-named','stable')
 yield make('stable-named-pin','stable',strategy='pin')
 yield make('beta-number','1.83.0-beta.1')
 yield make('beta-range','1.83.0-beta')
 yield make('beta-named','beta')
 yield make('beta-named-pin','beta',strategy='pin')
 yield make('nightly-date','nightly-2025-11-23')
 yield make('nightly-named','nightly')
 yield make('nightly-named-pin','nightly',strategy='pin')
 yield make('stable-exact-unstable-ok','1.82.0',ignore=False)
 yield make('stable-absent','1.80.0')
 yield make('nightly-absent','nightly-2025-11-22')
 yield make('host-stable','1.82.0-x86_64-unknown-linux-gnu')
 yield make('host-nightly','nightly-2025-11-23-x86_64-unknown-linux-gnu')
 yield make('path','unused',body='[toolchain]\npath = "./inert"\n')
 yield make('unspecified','unused',body='[toolchain]\nprofile = "minimal"\n')
 yield make('invalid','invalid')
 yield make('legacy-multiple','unused',legacy=True,body='1.82.0\n1.83.0\n')
 yield make('legacy-space','unused',legacy=True,body='  1.82.0  \r\n')
 yield make('toml-single-quoted','unused',body="[toolchain]\r\nchannel = '1.82.0' # pinned\r\n")

def controls():
 return [
  ['stable','1.83.0','replace'],['stable','1.83.0','pin'],['beta','1.83.0-beta.2','replace'],
  ['nightly','nightly-2025-11-24','replace'],['nightly','nightly-2025-11-24','pin'],
  ['1.82','1.83.0','replace'],['1.82','1.83.0','pin'],['1.83.0-beta','1.84.0-beta.1','replace'],
  ['1.83.0-beta.2','1.83.0','replace'],['1.83.0','1.83.0-beta.2','replace'],
  ['nightly-2025-11-23','nightly-2025-11-24','replace'],['nightly-2015-05-14','nightly-2015-05-15','replace'],
  ['1.82.0-x86_64-unknown-linux-gnu','1.83.0','replace'],['1.82.0-x86_64-unknown-linux-gnu','1.83.0-x86_64-unknown-linux-gnu','replace'],
  ['nightly-2025-11-23-x86_64-unknown-linux-gnu','nightly-2025-11-24-x86_64-unknown-linux-gnu','replace'],['1.82.0','nightly-2025-11-24','replace'],
  ['invalid','1.83.0','replace'],['1.83.0','1.83.1','replace']]

def capture(root):
 verify(root)
 with TemporaryDirectory() as home:
  proc=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={home}',f'--allow-fs-write={home}','--input-type=module','-e',SOURCE],cwd=root,env={'PATH':os.environ['PATH'],'HOME':home,'LOG_LEVEL':'fatal','RENOVATE_X_IGNORE_RE2':'true'},input=json.dumps(dict(registry=REGISTRY,endpoint=ENDPOINT,body=BODY,cases=list(cases()),controls=controls())).encode(),capture_output=True,check=True,timeout=120)
 return load(proc.stdout)

def validate(result):
 expected_releases=[('1.82.0','2024-10-18'),('1.82.1','2024-10-20'),('1.83.0-beta.1','2024-11-01'),('1.83.0-beta.2','2024-11-05'),('1.83.0','2024-11-25'),('1.84.0-beta.1','2025-01-01'),('1.84.0','2025-01-15'),('2.0.0','2025-02-01'),('nightly-2025-11-23','2025-11-23'),('nightly-2025-11-24','2025-11-24'),('nightly-2025-11-25','2025-11-25')]
 require(result['observed']==dict(releases=[[v,d+'T00:00:00.000Z'] for v,d in expected_releases],sourceUrl='https://github.com/rust-lang/rust',homepage='https://rust-lang.org/',changelogUrl='https://github.com/rust-lang/rust/blob/main/RELEASES.md',routes=[ENDPOINT],keys=[[REGISTRY,True]]))
 exact=[('1.84.0','1.84.0','minor'),('2.0.0','2.0.0','major')]
 partial=[('1.84.0','1.84','minor'),('2.0.0','2.0','major')]
 expectations={
  'stable-exact':('1.82.0',exact),'stable-patch':('1.82.1',exact),'stable-partial':('1.82.1',partial),'stable-partial-pin':('1.82.1',[('1.82.1','1.82.1','pin')]+partial),
  'stable-named':('2.0.0',[]),'stable-named-pin':('2.0.0',[('2.0.0','2.0.0','pin')]),'beta-number':('1.83.0-beta.1',exact),'beta-range':('1.83.0-beta.2',[('1.84.0','1.84.0-beta','minor'),('2.0.0','2.0.0-beta','major')]),
  'beta-named':('1.84.0-beta.1',[]),'beta-named-pin':('1.84.0-beta.1',[('1.84.0-beta.1','1.84.0-beta.1','pin')]),'nightly-date':('nightly-2025-11-23',[('nightly-2025-11-25','nightly-2025-11-25','patch')]),
  'nightly-named':('nightly-2025-11-25',[]),'nightly-named-pin':('nightly-2025-11-25',[('nightly-2025-11-25','nightly-2025-11-25','pin')]),'stable-exact-unstable-ok':('1.82.0',exact),'stable-absent':('1.80.0',exact),'nightly-absent':('nightly-2025-11-25',[]),'host-stable':('1.82.0',[]),'host-nightly':('nightly-2025-11-25',[]),'legacy-space':('1.82.0',exact),'toml-single-quoted':('1.82.0',exact)}
 skipped={'path':'path-dependency','unspecified':'unspecified-version','invalid':'invalid-version'}
 require(len(result['profiles'])==len(list(cases()))==24)
 for c,p in zip(cases(),result['profiles']):
  require(p['name']==c['name'])
  if c['name']=='legacy-multiple':require(p['extracted'] is None and p['lookup'] is None);continue
  dep=p['extracted']['dep'];require(dep[:3]==['rust','rust-version','toolchain'])
  scope=p['extracted']['scope'];require(scope['directory']=='' and scope['precedence']==(1 if c['file']=='rust-toolchain' else 0))
  if c['name'] in skipped:require(dep[-1]==skipped[c['name']] and p['lookup'] is None);continue
  value=dep[3];current,updates=expectations[c['name']];require(dep[-1] is None)
  expected_updates=[[v,n,t,False,c['manifest'].replace(value,n,1)] for v,n,t in updates]
  require(p['lookup']==dict(current=current,range='pin' if c['strategy']=='pin' else 'replace',skip=None,warnings=0,updates=expected_updates))
  constraint=scope['constraints']['rust']['value'];require(constraint==(value if value.replace('.','').isdigit() else None))
 require(len(result['controls'])==18 and all(c[:3]==x for c,x in zip(result['controls'],controls())))
 require(result['controls'][5][11]=='1.83' and result['controls'][7][11]=='1.84.0-beta' and result['controls'][11][8]==0 and result['controls'][12][6] is False and result['controls'][13][6] is True and result['controls'][16][3] is False)

def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('--capture',type=Path);a=p.parse_args()
 try:
  result=capture(a.root.resolve(strict=True));validate(result)
  fixed=Path(__file__).resolve().parents[1]/'fixtures/rust-toolchain-release-source.reference.json'
  require((json.dumps(result,sort_keys=True,separators=(',',':'))+'\n').encode()==fixed.read_bytes())
  if a.capture:a.capture.write_text(json.dumps(result,sort_keys=True,separators=(',',':'))+'\n')
  print(json.dumps(dict(revision=REVISION,profiles=len(result['profiles']),release_rows=len(result['observed']['releases']),source_updates=sum(len(p['lookup']['updates']) for p in result['profiles'] if p['lookup']),channel_controls=len(result['controls'])),sort_keys=True))
 except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):p.exit(1,'Fixed Rust toolchain source comparison failed\n')
if __name__=='__main__':main()
