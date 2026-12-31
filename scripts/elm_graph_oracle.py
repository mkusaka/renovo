#!/usr/bin/env python3
"""Pinned actual Elm application artifact consistency, complete reviewed receipts."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from groups_oracle import verify
from literal_manager_profiles_oracle import run_node

FILE="app/elm.json"
BASE="1"*40
COMPILER="0.19.0 <= v < 0.20.0"
APP={"type":"application","elm-version":"0.19.1","dependencies":{"direct":{"org/widget":"1.0.0"},"indirect":{"org/other":"2.0.0"}}}


def published(name,version,deps=None,compiler=COMPILER):
    return {"type":"package","name":name,"version":version,"elm-version":compiler,"dependencies":deps or {},
            "test-dependencies":{"org/unneeded":"1.0.0 <= v < 2.0.0"}}


def endpoint(name,version): return f"https://package.elm-lang.org/packages/{name}/{version}/elm.json"
def receipt(name,version,body):
    raw=json.dumps(body)
    return dict(name=name,version=version,endpoint=endpoint(name,version),manifest=raw,sha256=hashlib.sha256(raw.encode()).hexdigest())


def base_receipts():
    return [receipt("org/widget","1.0.0",published("org/widget","1.0.0",{"org/other":"2.0.0 <= v < 3.0.0"})),
            receipt("org/other","2.0.0",published("org/other","2.0.0"))]


def change(doc,name,value):
    if name=="elm/compiler": doc["elm-version"]=value
    else:
        for kind in ("dependencies","test-dependencies"):
            for rows in doc.get(kind,{}).values():
                if name in rows: rows[name]=value


def case(name,changes,extra,source_ok,native_ok,original=APP,override=None):
    before=copy.deepcopy(original);after=copy.deepcopy(before);updates=[]
    for dep,old,new in changes:
        change(after,dep,new)
        updates.append(dict(dep=dict(manager="elm",datasource="github-tags" if dep=="elm/compiler" else "elm-package",name=dep,current=old,file=FILE),next=new))
    receipts=base_receipts()+copy.deepcopy(extra)
    if override is not None: receipts=override(receipts)
    raw=json.dumps(before)
    request=dict(base=BASE,file=FILE,source=raw,source_sha256=hashlib.sha256(raw.encode()).hexdigest(),group=dict(name="reviewed",updates=updates),receipts=receipts)
    return dict(name=name,before=before,after=after,request=request,source_ok=source_ok,native_ok=native_ok)


def fixtures():
    stable=receipt("org/widget","1.1.0",published("org/widget","1.1.0",{"org/other":"2.0.0 <= v < 3.0.0"}))
    changed=receipt("org/widget","1.2.0",published("org/widget","1.2.0",{"org/other":"3.0.0 <= v < 4.0.0"}))
    other=receipt("org/other","3.0.0",published("org/other","3.0.0"))
    missing_dep=receipt("org/widget","1.3.0",published("org/widget","1.3.0",{"org/missing":"1.0.0 <= v < 2.0.0"}))
    wrong_identity=receipt("org/widget","1.1.0",published("org/private","1.1.0",{"org/other":"2.0.0 <= v < 3.0.0"}))
    extra=receipt("org/unneeded","1.0.0",published("org/unneeded","1.0.0"))
    duplicate=copy.deepcopy(APP);duplicate["test-dependencies"]={"direct":{"org/widget":"1.0.0"}}
    return [
        case("same-edges",[("org/widget","1.0.0","1.1.0")],[stable],True,True),
        case("paired-edges",[("org/widget","1.0.0","1.2.0"),("org/other","2.0.0","3.0.0")],[changed,other],True,True),
        case("lower-upper",[("elm/compiler","0.19.1","0.19.2")],[],True,True),
        case("upper-excluded",[("elm/compiler","0.19.1","0.20.0")],[],False,False),
        case("inconsistent-child",[("org/widget","1.0.0","1.2.0")],[changed],False,False),
        case("unlisted-child",[("org/widget","1.0.0","1.3.0")],[missing_dep],False,False),
        case("missing-published",[("org/widget","1.0.0","1.1.0")],[],False,False),
        case("ambiguous-identical-role",[("org/widget","1.0.0","1.1.0")],[stable],True,False,original=duplicate),
        case("wrong-body-identity",[("org/widget","1.0.0","1.1.0")],[wrong_identity],True,False),
        case("unconsumed-receipt",[("org/widget","1.0.0","1.1.0")],[stable,extra],True,False),
    ]

SOURCE=r"""
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {Http} from './lib/util/http/index.ts';
import {readFileSync} from 'node:fs';
import {updateArtifacts} from './lib/modules/manager/elm/artifacts.ts';
await init(); GlobalConfig.set({localDir:process.env.HOME});
const result=[];
for (const input of JSON.parse(readFileSync(0,'utf8'))) {
 reset();
 const docs=new Map(input.request.receipts.map(r=>[r.endpoint,JSON.parse(r.manifest)]));
 const requests=[];
 Http.prototype.getJson=async(url,schema)=> {
    requests.push(url); if(!docs.has(url)) throw Error('unobserved fixed package');
    return {body:schema.parse(docs.get(url))};
 };
 const artifacts=await updateArtifacts({packageFileName:'elm.json',newPackageFileContent:JSON.stringify(input.after)});
 if(artifacts!==null&&(!Array.isArray(artifacts)||artifacts.length!==1||artifacts[0].artifactError?.fileName!=='elm.json'))throw Error('unexpected artifact shape');
 result.push([input.name,artifacts===null,requests.sort()]);
}
console.log(JSON.stringify({rows:result}));
"""


def capture(root):
    verify(root);cases=fixtures()
    with TemporaryDirectory() as home:
        result=load(run_node(root,home,SOURCE,cases))
    require(len(result["rows"])==len(cases))
    for item,(name,passed,requests) in zip(cases,result["rows"]):
        expected=set()
        for section in ("dependencies","test-dependencies"):
            for rows in item["after"].get(section,{}).values():
                expected.update(endpoint(k,v) for k,v in rows.items())
        require(name==item["name"] and passed==item["source_ok"] and requests==sorted(expected))
    return len(cases)


def run(binary,payload):
    with TemporaryDirectory() as cwd:
        return subprocess.run([binary,"verify-elm-application"],cwd=cwd,env={},input=json.dumps(payload).encode(),capture_output=True,timeout=30)


def replay(binary):
    successes=holds=0
    for item in fixtures():
        result=run(binary,item["request"])
        if item["native_ok"]:
            require(result.returncode==0 and not result.stderr)
            report=load(result.stdout);expected=json.dumps(item["after"])
            require(report["files"]=={FILE:expected} and report["target_sha256"]==hashlib.sha256(expected.encode()).hexdigest())
            require(report["graph_verified"] and not report["executable"] and not report["full_config_supported"])
            require(report["old_packages"]==report["target_packages"]==2)
            successes+=1
        else:
            require(result.returncode==1 and not result.stdout and result.stderr==b"renovo: invalid or inconsistent reviewed Elm application graph\n")
            holds+=1
    for field in ("source_sha256","base"):
        req=copy.deepcopy(fixtures()[0]["request"]);req[field]="0"*64
        result=run(binary,req);require(result.returncode==1 and not result.stdout);holds+=1
    for field in ("sha256","endpoint","version"):
        req=copy.deepcopy(fixtures()[0]["request"]);req["receipts"][-1][field]="foreign"
        result=run(binary,req);require(result.returncode==1 and not result.stdout);holds+=1
    return dict(exact_graph_previews=successes,held_controls=holds,executable=False)


def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument("root",type=Path);parser.add_argument("--binary",type=Path);args=parser.parse_args()
    result=dict(revision=REVISION,source_artifact_comparisons=capture(args.root.resolve()))
    if args.binary: result.update(replay(args.binary.resolve()))
    print(json.dumps(result,sort_keys=True))

if __name__=="__main__": main()
