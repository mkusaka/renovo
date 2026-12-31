#!/usr/bin/env python3
"""Actual fixed Julia project identity, General metadata and compat stages."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from groups_oracle import verify

UUID="00000000-0000-4000-8000-000000000001"
FIXTURE=f"""[deps]
Fixture="{UUID}"
Dates="00000000-0000-4000-8000-000000000002"
Local="00000000-0000-4000-8000-000000000003"
Git="00000000-0000-4000-8000-000000000004"
[weakdeps]
Weak="00000000-0000-4000-8000-000000000005"
[extras]
Extra="00000000-0000-4000-8000-000000000006"
[targets]
test=["Extra"]
[sources]
Local={{path="../local"}}
Git={{url="https://example.invalid/git"}}
[compat]
Fixture="=1.2.3"
Weak="1.2"
Extra="^1.2.3"
Dates="1.0"
Local="1.0"
Git="1.0"
CompatOnly="1.2.3"
julia="1.12"
"""
PROBE=r"""
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig} from './lib/config/index.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {JuliaDatasource} from './lib/modules/datasource/julia/index.ts';
import {Http} from './lib/util/http/index.ts';
import {extractPackageFile} from './lib/modules/manager/julia/extract.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {reset} from './lib/util/cache/memory/index.ts';
await init(); GlobalConfig.set({localDir:process.env.HOME});
const {fixture,uuid,cases}=JSON.parse(readFileSync(0,'utf8'));
mock.timers.enable({apis:['Date'],now:1798761600000});
const root='https://juliaregistries.github.io/GeneralMetadata.jl/api/Fixture/';
const extracted=(await extractPackageFile(fixture,'Project.toml')).deps.map(d=>{
  normalizeDepNames(d);
  return [d.depName,d.packageName,d.currentValue,d.datasource,d.depType,d.skipReason??null];
});
const registry=[];
for(const [label,name,info,registryUrl] of [
  ['exact','Fixture='+uuid,{uuid,repo:'https://example.invalid/source',subdir:'src'},'General'],
  ['casefold','Fixture='+uuid.toUpperCase(),{uuid},'General'],
  ['wrong','Fixture='+uuid,{uuid:'00000000-0000-4000-8000-000000000009'},'General'],
  ['missing','Fixture='+uuid,null,'General'],
  ['name-only','Fixture',{uuid},'General'],
  ['custom-held','Fixture='+uuid,{uuid},'https://example.invalid/registry']
]) {
  reset();
  const requests=[];
  let unexpected=0;
  const versions={'1.2.3':{registered:'2026-12-01T00:00:00Z'},
                  '1.2.4':{registered:'2026-12-02T00:00:00Z',yanked:'yes'},
                  '1.3.0':{}};
  Http.prototype.getJson=async (url,opts,schema)=>{
    requests.push(url);
    if(url!==root+'info.json'&&url!==root+'versions.json') {unexpected++;throw Error('unexpected intercepted request');}
    return {body:schema.parse(url.endsWith('info.json')?info:versions)};
  };
  const res=await new JuliaDatasource().getReleases({packageName:name,registryUrl});
  if(unexpected) throw Error('unexpected Julia General route');
  registry.push([label,requests.sort(),res?.releases.map(r=>[r.version,!!r.isDeprecated,r.releaseTimestamp??null])??null,
                res?.sourceUrl??null,res?.sourceDirectory??null]);
}
const lookups=[];
for(const item of cases) {
  reset();
  const source='[deps]\nFixture="'+uuid+'"\n[compat]\nFixture="'+item.current+'"\n';
  const dep=(await extractPackageFile(source,'Project.toml')).deps[0];
  normalizeDepNames(dep);
  const config={...getManagerConfig(getConfig(),'julia'),...dep,manager:'julia',packageFile:'Project.toml',
                rangeStrategy:item.strategy??'auto',pinDigests:false};
  let calls=0;
  getDatasourceFor('julia').getReleases=async()=>{
    calls++;
    return {releases:item.releases.map(version=>({version}))};
  };
  const {err,val}=(await lookupUpdates(config)).unwrap();
  if(err||!val||calls!==1) throw Error('unexpected Julia lookup result');
  lookups.push({current:val.currentVersion??null,range:resolveRangeStrategy(config),skip:val.skipReason??null,
      warnings:val.warnings.length,updates:val.updates.map(u=>[u.newVersion,u.newValue,u.updateType,u.isLockfileUpdate??false])});
}
console.log(JSON.stringify({extracted,registry,lookups}));
"""

def cases():
    catalog=["1.2.3","1.2.4","1.3.0","2.0.0"]
    return [
        dict(current="=1.2.3",releases=catalog),
        dict(current="= 1.2.3",releases=catalog),
        dict(current="1.2.3",releases=catalog),
        dict(current="1.2.3",releases=catalog,strategy="replace"),
        dict(current="1.2.3",releases=catalog,strategy="bump"),
        dict(current="1.2",releases=catalog),
        dict(current="~1.2.3",releases=catalog),
        dict(current="^1.2.3",releases=catalog),
        dict(current="0.2.3",releases=["0.2.3","0.2.4","0.3.1","1.0.2"]),
        dict(current="=1.2.3",releases=["2.0.0"]),
        dict(current="=1.2.3",releases=[]),
        dict(current="1.2.3",releases=["2.0.0"]),
        dict(current="1.2.3",releases=["1.2.3"]),
    ]

def capture(root):
    verify(root)
    with TemporaryDirectory() as home:
        run=subprocess.run(["node","--permission","--allow-fs-read=.",f"--allow-fs-read={home}",
                           "--input-type=module","-e",PROBE],cwd=root,
                          env={"PATH":os.environ["PATH"],"HOME":home,"LOG_LEVEL":"fatal",
                               "RENOVATE_X_IGNORE_RE2":"true"},
                          input=json.dumps(dict(fixture=FIXTURE,uuid=UUID,cases=cases())).encode(),
                          capture_output=True,check=True,timeout=120)
    return load(run.stdout)
def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument("root",type=Path)
    args=parser.parse_args()
    actual=capture(args.root.resolve())
    expected=load((Path(__file__).resolve().parents[1]/"fixtures/julia-source-observations.json").read_bytes())
    require(actual==expected)
    print(json.dumps(dict(revision=REVISION,extracted=len(actual["extracted"]),
                          registry_profiles=len(actual["registry"]),lookup_profiles=len(actual["lookups"]),
                          selected_updates=sum(len(row["updates"]) for row in actual["lookups"])),sort_keys=True))
if __name__=="__main__":main()
