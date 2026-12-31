#!/usr/bin/env python3
"""Compare real fixed Elm schemas and exact literal lookup; no registry access."""
import argparse
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require, unique
from ecosystem_literal_oracle import CASES, PROBE
from groups_oracle import verify
from literal_manager_profiles_oracle import run_node

APP = {"type":"application","elm-version":"0.19.1","source-directories":["src"],
       "dependencies":{"direct":{"org/direct":"1.2.3"},"indirect":{"org/transitive":"1.2.3"}},
       "test-dependencies":{"direct":{"org/test":"1.2.3"},"indirect":{"org/test-helper":"1.2.3"}}}
PKG = {"type":"package","name":"org/example","version":"1.0.0","elm-version":"0.19.0 <= v < 0.20.0",
       "dependencies":{"org/direct":"1.0.0 <= v < 2.0.0"},"test-dependencies":{"org/test":"1.0.0 <= v < 2.0.0"}}
COMPILER = lambda v: ["elm","elm/compiler","github-tags",v,"elm-version"]
PACKAGE = lambda name,v,role: [name,name,"elm-package",v,role]
SCHEMAS = (
    (APP,[PACKAGE("org/direct","1.2.3","dependencies:direct"),PACKAGE("org/transitive","1.2.3","dependencies:indirect"),PACKAGE("org/test","1.2.3","test-dependencies:direct"),PACKAGE("org/test-helper","1.2.3","test-dependencies:indirect"),COMPILER("0.19.1")]),
    ({"type":"application","elm-version":"0.19.1"},[COMPILER("0.19.1")]),
    (PKG,[PACKAGE("org/direct","1.0.0 <= v < 2.0.0","dependencies"),PACKAGE("org/test","1.0.0 <= v < 2.0.0","test-dependencies"),COMPILER("0.19.0 <= v < 0.20.0")]),
    ({"type":"package","elm-version":"0.19.1"},[COMPILER("0.19.1")]),
    ({"type":"application","dependencies":{"direct":{"org/direct":"1.2.3"}}},[]),
    ({"type":"unsupported","elm-version":"0.19.1"},[]),
    ({"type":"application","elm-version":"0.19.1","dependencies":{"direct":[]}},[]),
    ({"type":"application","elm-version":"0.19.1","source-directories":[1]},[]),
    ({"type":"package","elm-version":"0.19.1","name":1},[]),
)
EXTRACT = r"""
import {readFileSync} from 'node:fs';
import {init} from './lib/logger/index.ts';
import {extractPackageFile} from './lib/modules/manager/elm/extract.ts';
await init();
const rows=JSON.parse(readFileSync(0,'utf8')).map(s=>
 (extractPackageFile(JSON.stringify(s),'elm.json')?.deps??[]).map(d=>
  [d.depName,d.packageName??d.depName,d.datasource,d.currentValue,d.depType]));
console.log(JSON.stringify({rows}));
"""
KINDS = (("elm","elm-package","elm","org/direct"),("elm","github-tags","elm","elm/compiler"))


def source(root):
    verify(root)
    with TemporaryDirectory() as home:
        actual = load(run_node(root,home,EXTRACT,[row for row,_ in SCHEMAS]))
        require(actual == {"rows":[expected for _,expected in SCHEMAS]})
        cases = [(*kind,current,releases,expected) for kind in KINDS for current,releases,expected in CASES]
        actual_lookup=load(run_node(root,home,PROBE,[list(row[:-1]) for row in cases]))
        require(actual_lookup == {"rows":[[sorted(row[-1]),int(not row[-2])] for row in cases]})
    return len(cases)


def call(binary, args, value):
    with TemporaryDirectory() as cwd:
        return subprocess.run([binary,*args],cwd=cwd,env={},input=json.dumps(value).encode(),
                              capture_output=True,timeout=30)


def expect(binary,args,value):
    proc=call(binary,args,value)
    require(proc.returncode==0 and not proc.stderr)
    return load(proc.stdout)


def replay(binary):
    for value,rows in SCHEMAS:
        request={"files":{"elm.json":json.dumps(value)},"config":"{}","releases":{}}
        proc=call(binary,["extract"],request)
        require(proc.returncode==0 and not proc.stderr)
        actual=json.loads(proc.stdout,object_pairs_hook=unique)
        require(isinstance(actual,list))
        require(sorted((r["name"],r["datasource"],r["current"]) for r in actual)==
                sorted((r[1],r[2],r[3]) for r in rows))
    matches=holds=edits=0
    for source_name,vkind,_,name in KINDS:
        for current,releases,expected in CASES:
            manifest=({"type":"application","elm-version":"0.19.1","dependencies":{"direct":{name:current}}}
                      if vkind=="elm-package" else {"type":"application","elm-version":current})
            raw=json.dumps(manifest)+"\n"
            catalog={vkind+":"+name:releases}
            if vkind=="elm-package": catalog["github-tags:elm/compiler"]=["0.19.1"]
            for command,config in (("plan-evidence",{"versioning":"elm"}),("plan-renovate-defaults",{})):
                req={"files":{"elm.json":raw},"config":json.dumps(config),"releases":catalog}
                report=expect(binary,[command],req)
                updates=[u for group in report["groups"] for job in group["jobs"] for u in job["updates"]]
                require(sorted(u["next"] for u in updates)==sorted(expected))
                require(all(u["dep"]["name"]==name and u["dep"]["datasource"]==vkind for u in updates))
                matches+=1
                for group in report["groups"]:
                    update,=[u for job in group["jobs"] for u in job["updates"]]
                    result=call(binary,["patch",group["name"]],req)
                    if vkind=="elm-package":
                        require(result.returncode==1 and result.stdout==b"" and result.stderr==b"renovo: Elm application requires reviewed published dependency graph\n")
                        holds+=1
                    elif command=="plan-evidence":
                        require(result.returncode==0 and not result.stderr and load(result.stdout)=={"elm.json":raw.replace(current,update["next"])})
                        edits+=1
    return dict(schemas=len(SCHEMAS),declarations=sum(len(rows) for _,rows in SCHEMAS),native_comparisons=matches,application_graph_holds=holds,empty_app_exact_edits=edits)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--binary",type=Path)
    args=parser.parse_args()
    result={"revision":REVISION,"source_exact_lookups":source(args.root.resolve())}
    if args.binary: result.update(replay(args.binary.resolve()))
    print(json.dumps(result,sort_keys=True))

if __name__=="__main__": main()
