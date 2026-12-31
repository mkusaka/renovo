#!/usr/bin/env python3
"""Fixed actual Hackage/PVP Cabal scope, source selection and widened constraints."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from compare import REVISION, load, require
from groups_oracle import verify

PROBE=r"""
import {readFileSync} from 'node:fs';
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig} from './lib/config/index.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {HackageDatasource} from './lib/modules/datasource/hackage/index.ts';
import {extractPackageFile} from './lib/modules/manager/haskell-cabal/index.ts';
import {api as pvp} from './lib/modules/versioning/pvp/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {reset} from './lib/util/cache/memory/index.ts';
await init();GlobalConfig.set({localDir:process.env.HOME});
const items=JSON.parse(readFileSync(0,'utf8'));const reports=[];
for(const item of items){
 reset();const res=extractPackageFile(item.manifest,'sample.cabal');const rows=[];
 for(const dep of res.deps){
  normalizeDepNames(dep);const config={...getManagerConfig(getConfig(),'haskell-cabal'),...dep,manager:'haskell-cabal',packageFile:'sample.cabal',rangeStrategy:item.strategy,ignoreDeprecated:item.ignore,pinDigests:false};
  const endpoint='https://hackage.haskell.org/package/'+encodeURIComponent(dep.packageName)+'.json';
  let requests=0,unexpected=0;const ds=new HackageDatasource();ds.http={getJson:async (url,schema)=>{
    if(url!==endpoint){unexpected++;throw Error('unexpected Hackage route');}requests++;
    return {body:schema.parse(item.catalog)};
  }};
  const result=await ds.getReleases({packageName:dep.packageName,registryUrl:'https://hackage.haskell.org/'});
  let lookups=0;getDatasourceFor('hackage').getReleases=async()=>{lookups++;return result;};
  const {err,val}=(await lookupUpdates(config)).unwrap();
  if(err||!val||unexpected||requests!==1)throw Error('invalid pinned PVP lookup');
  rows.push({dep:[dep.depName,dep.packageName,dep.currentValue,dep.datasource,dep.versioning,dep.replaceString],
    releases:result?.releases.map(r=>[r.version,!!r.isDeprecated,r.changelogUrl])??[],
    range:resolveRangeStrategy(config),lookups,current:val.currentVersion??null,skip:val.skipReason??null,warnings:val.warnings.length,
    updates:val.updates.map(u=>[u.newVersion,u.newValue,u.updateType,u.isLockfileUpdate??false])});
 }
 reports.push(rows);
}
const ordering=[];
for(const [a,b] of [['1.1.0','1.10.0'],['1.2','1.2.0'],['1.2.3.4','1.2.3.5'],['1.2.3','1.2.4'],['1.2.3','1.3.0'],['1.1.0','1.1.1'],['0.1.2','1.0.0'],['1.2.3.0','1.2.3']]){
 ordering.push([a,b,pvp.equals(a,b),pvp.isGreaterThan(a,b),pvp.isSame('major',a,b),pvp.isSame('minor',a,b),pvp.getMajor(a),pvp.getMajor(b)]);
}
console.log(JSON.stringify({reports,ordering}));
"""

def case(current,catalog,*,strategy='auto',ignore=True,manifest=None,label=None):
 if manifest is None:manifest='cabal-version: 3.0\nname: sample\nversion: 0.1.0.0\nlibrary\n  build-depends: widget '+current+'\n'
 return dict(label=label or current,manifest=manifest,catalog=catalog,strategy=strategy,ignore=ignore)

def cases():
 full={v:'normal' for v in ['1.2','1.2.0','1.2.1','1.2.1.1','1.2.9','1.3.0','1.10.0','2.0.0.0']}
 yield case('>=1.2 && <1.3',full)
 yield case('<1.3 && >=1.2',full)
 yield case('>=1.2&&<1.3',full)
 yield case('>=1.2.0 && <1.3',full)
 yield case('>=1.2 && <1.2.5',full)
 yield case('>=1.2 && <1.3',{'1.3.0':'normal','1.10.0':'normal'})
 yield case('>=1.2 && <1.3',{'1.0.0':'normal','1.1.1':'normal'})
 yield case('>=1.2 && <1.3',{})
 yield case('>=1.2 && <1.3',{'1.2.2':'normal','1.3.0':'deprecated','1.4.0':'unpreferred'})
 yield case('>=1.2 && <1.3',{'1.2.2':'deprecated','1.3.0':'deprecated','1.4.0':'unpreferred'})
 yield case('>=1.2 && <1.3',{'1.2.2':'normal','1.3.0':'deprecated'},ignore=False)
 for current in ['==1.2.3','== 1.2.3','^>=1.2.3','>=1.2','1.2.3','','>=1.2 && <1.3 || >=2.0 && <2.1']:
  yield case(current,full)
 for strategy in ['replace','bump','pin','widen']:
  yield case('>=1.2 && <1.3',full,strategy=strategy)
 yield case('>=1.2 && <1.3',{'1.2.1':'normal','1.2.9':'deprecated','1.3.1':'normal'},label='prefer-nondeprecated-current')
 yield case('>=1.2 && <1.3',{'1.2.1':'normal','1.2.9':'deprecated','1.3.1':'normal'},ignore=False,label='prefer-current-with-ignore-off')
 yield case('>=1.1 && <1.2',{'1.1.0':'normal','1.10.0':'normal'},label='major-float-collision')
 yield case('>=1.2.3 && <1.2.3.1',{'1.2.3':'normal','1.2.3.1':'normal','1.2.3.2':'normal'},label='four-component-patch')
 yield case('>=1.2 && <1.2.0',{'1.2':'normal','1.2.0':'normal'},label='length-distinct-minor')
 yield case('>=1.2 && <2.0',{'1.2.1':'normal','1.3.0':'unpreferred'},label='already-covered')
 yield case('unused',full,label='multiline',manifest='cabal-version: 3.0\nname: sample\nlibrary\n  build-depends:\n    widget >=1.2 && <1.3,\n    -- comment\n    other >=1.2 && <1.3\n  default-language: Haskell2010\n')
 yield case('unused',full,label='two-stanzas',manifest='cabal-version: 3.0\nname: sample\nlibrary\n  build-depends: widget >=1.2 && <1.3\nexecutable tool\n  build-depends: widget >=1.2 && <1.3\n')

def capture(root,items):
 verify(root)
 with TemporaryDirectory() as home:
  r=subprocess.run(['node','--permission','--allow-fs-read=.',f'--allow-fs-read={home}','--input-type=module','-e',PROBE],cwd=root,env={'PATH':os.environ['PATH'],'HOME':home,'LOG_LEVEL':'fatal','RENOVATE_X_IGNORE_RE2':'true'},input=json.dumps(items).encode(),capture_output=True,check=True,timeout=120)
 return load(r.stdout)

def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);args=p.parse_args();items=list(cases());report=capture(args.root.resolve(),items)
 expected=load((Path(__file__).resolve().parents[1]/'fixtures/pvp-cabal-source-observations.json').read_bytes());require(report==expected)
 print(json.dumps(dict(revision=REVISION,source_profiles=len(items),source_declarations=sum(map(len,report['reports'])),source_updates=sum(len(x['updates']) for row in report['reports'] for x in row),ordering_controls=len(report['ordering'])),sort_keys=True))
if __name__=='__main__':main()
