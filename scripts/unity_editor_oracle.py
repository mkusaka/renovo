#!/usr/bin/env python3
"""Fixed actual Unity editor extraction/version/revision source and bounded preview."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require, unique
from groups_oracle import verify
from literal_manager_profiles_oracle import run_node
from ecosystem_literal_oracle import PROBE

PATH = "ProjectSettings/ProjectVersion.txt"
BASE = "1" * 40
RELEASES = [dict(version=v,revision=d) for v,d in (
    ("2022.3.11f1","abcdef123456"),("2022.3.12f1","abcdee123456"),
    ("2022.4.1f1","abcddd123456"),("2023.1.0c1","abcccc123456"))]
CURRENT, PATCH, MINOR, MAJOR = RELEASES

def pair_value(row): return f'{row["version"]} ({row["revision"]})'

def body(row, reverse=False, newline="\n"):
    lines=[f'm_EditorVersion: {row["version"]}',f'm_EditorVersionWithRevision: {pair_value(row)}']
    if reverse: lines.reverse()
    return newline.join(["otherKey: keep",*lines,""])

SOURCE = r"""
import {init} from './lib/logger/index.ts';
import {readFileSync} from 'node:fs';
import {extractPackageFile} from './lib/modules/manager/unity3d/extract.ts';
import {Unity3dDatasource} from './lib/modules/datasource/unity3d/index.ts';
import {api} from './lib/modules/versioning/unity3d/index.ts';
await init();
const {body,releases}=JSON.parse(readFileSync(0,'utf8'));
const ds=new Unity3dDatasource();
const requests=[];
ds.http.getJson=async (url,schema)=> {
 requests.push(url);
 const payload={total:releases.length,results:releases.map(r=>({version:r.version,shortRevision:r.revision,releaseDate:'2026-12-01T00:00:00Z',releaseNotes:{url:'https://unity.com/'}}))};
 return {body:schema.parse(payload)};
};
const plain=(await ds.getByStream(Unity3dDatasource.streams.lts,false)).releases.map(r=>r.version);
const hashed=(await ds.getByStream(Unity3dDatasource.streams.lts,true)).releases.map(r=>r.version);
const rows=extractPackageFile(body)?.deps.map(d=>[d.depName,d.packageName,d.currentValue,d.datasource]);
const labels=['2022.3.11a1','2022.3.11b1','2022.3.11p1','2022.3.11x1','2022.3.11f1','2022.3.11f2','2022.3.11c1','2022.3.12f1'];
const primitives=labels.map((v,i)=>[v,api.isStable(v),i>0?api.isGreaterThan(v,labels[i-1]):null]);
const revisionEqual=api.equals(hashed[0],hashed[0].replace('abcdef123456','0123456789ab'));
console.log(JSON.stringify({rows,plain,hashed,requests,primitives,revisionEqual}));
"""


def capture(root):
    verify(root)
    with TemporaryDirectory() as home:
        actual=load(run_node(root,home,SOURCE,dict(body=body(CURRENT),releases=RELEASES)))
        require(actual["rows"]==[["Unity Editor","m_EditorVersion",CURRENT["version"],"unity3d"],
                                ["Unity Editor","m_EditorVersionWithRevision",pair_value(CURRENT),"unity3d"]])
        require(actual["plain"]==[r["version"] for r in RELEASES] and actual["hashed"]==[pair_value(r) for r in RELEASES])
        require(actual["requests"]==["https://services.api.unity.com/unity/editor/release/v1/releases?stream=LTS&limit=25&offset=0"]*2)
        require(actual["primitives"]==[[v,stable,None if i==0 else True] for i,(v,stable) in enumerate((
            ("2022.3.11a1",False),("2022.3.11b1",False),("2022.3.11p1",False),("2022.3.11x1",False),
            ("2022.3.11f1",True),("2022.3.11f2",True),("2022.3.11c1",True),("2022.3.12f1",True)))])
        require(actual["revisionEqual"] is True)
        values=[("m_EditorVersion",[r["version"] for r in RELEASES]),("m_EditorVersionWithRevision",[pair_value(r) for r in RELEASES])]
        records=[]; expected=[]
        for name,versions in values:
            for catalog,updates in ((versions,[versions[2],versions[3]]),([versions[0],versions[1]],[versions[1]]),([versions[0]],[ ]),([],[])):
                records.append(["unity3d","unity3d","unity3d",name,versions[0],catalog])
                expected.append([sorted(updates),int(not catalog)])
        require(load(run_node(root,home,PROBE,records))=={"rows":expected})
    return len(records)


def canonical(releases): return hashlib.sha256(json.dumps(releases,separators=(",",":")).encode()).hexdigest()

def request(source,target=MINOR,releases=RELEASES):
    return dict(base=BASE,file=PATH,source=source,source_sha256=hashlib.sha256(source.encode()).hexdigest(),
                releases=releases,catalog_sha256=canonical(releases),target=target)


def run(binary,args,value):
    with TemporaryDirectory() as cwd:
        return subprocess.run([binary,*args],cwd=cwd,env={},input=json.dumps(value).encode(),capture_output=True,timeout=30)


def replay(binary):
    source=body(CURRENT)
    inventory=run(binary,["extract"],dict(files={PATH:source},config="{}",releases={}))
    require(inventory.returncode==0 and not inventory.stderr)
    observed=json.loads(inventory.stdout,object_pairs_hook=unique)
    require(isinstance(observed,list))
    require(sorted((row["name"],row["current"]) for row in observed)==
            sorted([("m_EditorVersion",CURRENT["version"]),("m_EditorVersionWithRevision",pair_value(CURRENT))]))
    positives=0
    for reverse,nl in [(False,"\n"),(True,"\r\n")]:
        for target in (PATCH,MINOR,MAJOR):
            original=body(CURRENT,reverse,nl)
            proc=run(binary,["preview-unity-editor-pair"],request(original,target))
            require(proc.returncode==0 and not proc.stderr)
            result=load(proc.stdout)
            expected=body(target,reverse,nl)
            require(result["new_source"]==expected and result["new_sha256"]==hashlib.sha256(expected.encode()).hexdigest())
            require(result["current"]==CURRENT and result["target"]==target and not any(result[k] for k in ("executable","full_config_supported","artifact_complete")))
            positives+=1
    same_tuple=dict(version="2022.3.11f2",revision="0123456789ab")
    unstable=dict(version="2022.3.12b1",revision="0123456789ab")
    bad=[request(source+"m_EditorVersion: 2022.3.11f1\n"),request(source.replace(pair_value(CURRENT),"2022.3.12f1 (abcdef123456)")),
         request(source.replace("m_EditorVersionWithRevision","unreviewedKey")),request(source,MINOR,[CURRENT,MINOR,MINOR]),
         request(source,MINOR,[MINOR]),request(source,MINOR,[CURRENT,PATCH]),request(source,same_tuple,[CURRENT,same_tuple]),
         request(source,unstable,[CURRENT,unstable]),request(source,CURRENT),{**request(source),"source_sha256":"0"*64},
         {**request(source),"catalog_sha256":"0"*64},{**request(source),"base":"0"*40},
         {**request(source),"file":"Packages/manifest.json"}]
    for item in bad:
        proc=run(binary,["preview-unity-editor-pair"],item)
        require(proc.returncode==1 and not proc.stdout and proc.stderr==b"renovo: invalid or unsupported paired Unity editor preview\n")
    return dict(previews=positives,negative_controls=len(bad),artifact_complete=False,executable=False)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--binary",type=Path)
    args=parser.parse_args()
    result=dict(revision=REVISION,source_lookup=capture(args.root.resolve()),actual_editor_identities=2,decoder_requests_mocked=2,primitive_comparisons=8)
    if args.binary: result.update(replay(args.binary.resolve()))
    print(json.dumps(result,sort_keys=True))

if __name__=="__main__": main()
