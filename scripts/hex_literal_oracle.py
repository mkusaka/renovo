#!/usr/bin/env python3
"""Fixed source Hex requirements in actual Mix and Rebar declaration scopes."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require, unique
from groups_oracle import verify

PROBE=r"""
import {readFileSync} from 'node:fs';
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig} from './lib/config/index.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {extractPackageFile as mix} from './lib/modules/manager/mix/extract.ts';
import {extractPackageFile as rebar} from './lib/modules/manager/rebar/extract.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {reset} from './lib/util/cache/memory/index.ts';
await init(); GlobalConfig.set({localDir:process.env.HOME});
const results=[];
for(const item of JSON.parse(readFileSync(0,'utf8'))) {
  reset();
  const {manager,content,catalog,strategy}=item;
  const file=manager==='mix'?'mix.exs':'rebar.config';
  const result=await (manager==='mix'?mix:rebar)(content,file);
  const deps=result?.deps??[];
  const rows=[];
  for(const raw of deps) {
    const dep=structuredClone(raw); normalizeDepNames(dep);
    const config={...getManagerConfig(getConfig(),manager),...dep,manager,packageFile:file,
                  rangeStrategy:strategy,pinDigests:false};
    let lookups=0;
    getDatasourceFor('hex').getReleases=async()=> {
      lookups++;
      return {releases:catalog.map(version=>({version}))};
    };
    const {err,val}=(await lookupUpdates(config)).unwrap();
    if(err||!val) throw Error('Unexpected fixed Hex source result');
    rows.push({dep:[dep.depName,dep.packageName,dep.currentValue??null,dep.datasource,dep.depType??null],
       range:resolveRangeStrategy(config),lookups,skip:val.skipReason??null,current:val.currentVersion??null,
       updates:val.updates.map(u=>[u.newVersion,u.newValue,u.updateType,u.isLockfileUpdate??false]),
       warnings:val.warnings.length});
  }
  results.push(rows);
}
console.log(JSON.stringify({rows:results}));
"""

def manifest(manager, requirement, alias=False, wrong_scope=False):
    if manager=="mix":
        tail=", hex: :other" if alias else ""
        dep='      {:fixture, "'+requirement+'"'+tail+'}'
        if wrong_scope:return "defmodule Fixture do\n  defp other do\n    [\n"+dep+"\n    ]\n  end\nend\n"
        return "defmodule Fixture.MixProject do\n  use Mix.Project\n  defp deps do\n    [\n"+dep+"\n    ]\n  end\nend\n"
    tail=", {pkg, other}" if alias else ""
    dep='  {fixture, "'+requirement+'"'+tail+'}'
    return "{"+("other" if wrong_scope else "deps")+", [\n"+dep+"\n]}.\n"

def cases():
    for manager in ("mix","rebar"):
        for current,catalog,strategy in (
            ("1.2.3",["1.2.3","1.2.4","1.3.0","2.0.0"],"auto"),
            ("== 1.2.3",["1.2.3","1.2.4","1.3.0","2.0.0"],"auto"),
            ("1.2.3",["1.2.4","1.3.0"],"auto"),
            ("== 1.2.3",["2.0.0"],"auto"),
            ("0.2.3",["0.3.0","1.0.0"],"auto"),
            ("1.2.3",[],"auto"),
            ("1.2.3",["1.0.0","1.2.2"],"auto"),
            ("1.2.3",["1.2.3"],"auto"),
            ("~> 1.2",["1.2.3","1.3.0","2.0.0"],"auto"),
            ("~> 1.2.3",["1.2.3","1.2.4","1.3.0","2.0.0"],"auto"),
            ("~> 1.2",["1.2.3","1.3.0","2.0.0"],"replace"),
            ("~> 1.2.3",["1.2.3","1.2.4","1.3.0","2.0.0"],"replace"),
        ):
            yield dict(manager=manager,current=current,content=manifest(manager,current),catalog=catalog,strategy=strategy)
        for control in ("alias","wrong_scope"):
            yield dict(manager=manager,current="1.2.3",control=control,content=manifest(manager,"1.2.3",alias=control=="alias",wrong_scope=control=="wrong_scope"),
                       catalog=["1.2.3","1.3.0"],strategy="auto")

# Fixed actual lookup observations retain both the selected registry
# release and the manifest replacement. A bare exact Hex requirement
# becomes an explicit "== " requirement upstream.
OBSERVED = (
    ("1.2.3",0,[("1.3.0","== 1.3.0","minor"),("2.0.0","== 2.0.0","major")]),
    ("1.2.3",0,[("1.3.0","== 1.3.0","minor"),("2.0.0","== 2.0.0","major")]),
    ("1.2.3",0,[("1.3.0","== 1.3.0","minor")]),
    ("1.2.3",0,[("2.0.0","== 2.0.0","major")]),
    ("0.2.3",0,[("0.3.0","== 0.3.0","minor"),("1.0.0","== 1.0.0","major")]),
    (None,1,[]),("1.2.3",0,[]),("1.2.3",0,[]),
    ("1.3.0",0,[("2.0.0","~> 2.0","major")]),
    ("1.2.4",0,[("1.3.0","~> 1.3.0","minor"),("2.0.0","~> 2.0.0","major")]),
    ("1.3.0",0,[("2.0.0","~> 2.0","major")]),
    ("1.2.4",0,[("1.3.0","~> 1.3.0","minor"),("2.0.0","~> 2.0.0","major")]),
    ("1.2.3",0,[("1.3.0","== 1.3.0","minor")]),
)

def expected(items):
    out=[]
    for i,item in enumerate(items):
        if item.get("control")=="wrong_scope":
            out.append([]);continue
        current,warnings,updates=OBSERVED[i%14]
        mix=item["manager"]=="mix"
        out.append([dict(dep=["fixture","other" if item.get("control")=="alias" else "fixture",
                              item["current"],"hex","prod" if mix else "default"],
                         range="update-lockfile" if mix and item["strategy"]=="auto" else "replace",
                         lookups=1,skip=None,current=current,warnings=warnings,
                         updates=[[*row,False] for row in updates])])
    return {"rows":out}

def capture(root,items):
    verify(root)
    with TemporaryDirectory() as home:
        run=subprocess.run(["node","--permission","--allow-fs-read=.",f"--allow-fs-read={home}",
                            "--input-type=module","-e",PROBE],cwd=root,
                           env={"PATH":os.environ["PATH"],"HOME":home,"LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true"},
                           input=json.dumps(items).encode(),capture_output=True,check=True,timeout=120)
    actual=load(run.stdout)
    require(actual==expected(items))
    return actual

def invoke(binary,args,request):
    return subprocess.run([binary,*args],env={},input=json.dumps(request).encode(),
                          capture_output=True,timeout=30)

def replay(binary,items):
    matches=edits=held=wrong=0
    fixed=expected(items)["rows"]
    for item,source_rows in zip(items,fixed,strict=True):
        manager=item["manager"]
        file="mix.exs" if manager=="mix" else "rebar.config"
        request=dict(files={file:item["content"]},releases={"hex:fixture":item["catalog"]},config="{}")
        if item.get("control")=="wrong_scope":
            proc=invoke(binary,["extract"],request)
            require(proc.returncode==0 and not proc.stderr and json.loads(proc.stdout,object_pairs_hook=unique)==[])
            wrong+=1
            continue
        hold=item["current"].startswith("~>") or item.get("control")=="alias"
        for command,config in (("plan-evidence",{"versioning":"hex"}),("plan-renovate-defaults",{})):
            request["config"]=json.dumps(config)
            run=invoke(binary,[command],request)
            if hold:
                require(run.returncode==1 and not run.stdout)
                held+=1;continue
            require(run.returncode==0 and not run.stderr)
            report=load(run.stdout)
            source,=source_rows
            require(report["dependencies"]==1 and len(report["warnings"])==source["warnings"])
            groups=report["groups"]
            updates=[u for group in groups for job in group["jobs"] for u in job["updates"]]
            require(sorted(u["next"] for u in updates)==sorted(row[1] for row in source["updates"]))
            require(all(u["dep"]==dict(manager=manager,datasource="hex",name="fixture",file=file,current=item["current"]) for u in updates))
            matches+=1
            if command=="plan-evidence":
                for group in groups:
                    update,=[u for job in group["jobs"] for u in job["updates"]]
                    patch=invoke(binary,["patch",group["name"]],request)
                    require(patch.returncode==0 and not patch.stderr and load(patch.stdout)=={
                        file:item["content"].replace(item["current"],update["next"])})
                    edits+=1
    require(matches==32 and held==20 and wrong==2)
    return dict(native_comparisons=matches,exact_manifest_edits=edits,scope_holds=held,wrong_scope_empty=wrong)

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("root",type=Path);p.add_argument("--binary",type=Path)
    args=p.parse_args();items=list(cases())
    actual=capture(args.root.resolve(),items)
    result=dict(revision=REVISION,source_profiles=len(items),source_declarations=sum(map(len,actual["rows"])),
                source_updates=sum(len(row["updates"]) for rows in actual["rows"] for row in rows))
    if args.binary: result.update(replay(args.binary.resolve(),items))
    print(json.dumps(result,sort_keys=True))
if __name__=="__main__":main()
