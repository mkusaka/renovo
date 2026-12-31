#!/usr/bin/env python3
"""Pinned actual Go directive/datasource/versioning and literal update source.
All release history text is inert synthetic input; no Go, external registry,
module resolution, or artifact creation is executed.
"""
import argparse
import json
import os
import re
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from groups_oracle import verify

REGISTRY="https://raw.githubusercontent.com/golang/website"
ENDPOINT=REGISTRY+"/HEAD/internal/history/release.go"

def history(items):
    result=["package history","", "var Releases = []*Release{"]
    for version,day,future in items:
        result+=["\t{",f"\t\tVersion: Version{{{version.replace('.', ', ')}}},"]
        if day is not None:result.append(f"\t\tDate: Date{{{', '.join(str(int(x)) for x in day.split('-'))}}},")
        if future:result.append("\t\tFuture: true,")
        result.append("\t},")
    return "\n".join(result+["}",""])

RELEASES=[
    ("1.16.0","2021-02-16",False),("1.16.4","2021-05-06",False),
    ("1.17.0","2021-08-16",False),("1.19.5","2023-01-10",False),
    ("1.20.0","2023-02-01",False),("1.20.5","2023-06-06",False),
    ("1.21.2","2023-10-05",False),("1.22.2","2024-04-03",False),
    ("2.0.0","2025-01-10",False),("2.1.0","2027-01-10",True),
    ("1.22.9",None,True)
]
BODY=history(RELEASES)
SOURCE=r"""
import {readFileSync} from 'node:fs';
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig} from './lib/config/index.ts';
import {GolangVersionDatasource} from './lib/modules/datasource/golang-version/index.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {extractPackageFile} from './lib/modules/manager/gomod/extract.ts';
import {updateDependency} from './lib/modules/manager/gomod/update.ts';
import {api as directive} from './lib/modules/versioning/go-mod-directive/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {reset} from './lib/util/cache/memory/index.ts';
await init();GlobalConfig.set({localDir:process.env.HOME});
const data=JSON.parse(readFileSync(0,'utf8'));const routes=[],keys=[];
const ds=new GolangVersionDatasource();
ds.cached=async(opts,cb)=>{keys.push([opts.key,opts.fallback]);return await cb({});};
ds.http.getText=async(url)=>{routes.push(String(url));if(String(url)!==data.endpoint)throw Error('unbound source endpoint');return {body:data.body,headers:{}};};
const result=await ds.getReleases({packageName:'go',registryUrl:data.registry});
const observed={releases:result.releases.map(r=>[r.version,r.releaseTimestamp??null]),homepage:result.homepage,sourceUrl:result.sourceUrl,routes,keys};
const profiles=[];
for(const c of data.cases){
  reset();const pkg=extractPackageFile(c.manifest);
  const deps=[];
  for(const d of pkg?.deps??[]){
    normalizeDepNames(d);
    const extracted={type:d.depType,name:d.depName,packageName:d.packageName,source:d.datasource,
      versioning:d.versioning??null,current:d.currentValue??null,skip:d.skipReason??null,line:d.managerData?.lineNumber??null,topic:d.commitMessageTopic??null};
    if(d.datasource!=='golang-version'||d.skipReason){deps.push({extracted,lookup:null});continue;}
    let calls=0;
    getDatasourceFor('golang-version').getReleases=async(config)=>{calls++;if(config.packageName!=='go')throw Error('unbound package');
      return {...result,releases:result.releases.filter(r=>c.catalog.includes(r.version))};};
    const cfg={...getManagerConfig(getConfig(),'gomod'),...d,manager:'gomod',packageFile:'go.mod',rangeStrategy:c.strategy,pinDigests:false};
    const {err,val}=(await lookupUpdates(cfg)).unwrap();if(err||!val)throw Error('lookup failure');
    const updates=[];
    for(const u of val.updates){
      const preview=updateDependency({fileContent:c.manifest,upgrade:{...cfg,...u}});
      updates.push([u.newVersion,u.newValue,u.updateType,u.isLockfileUpdate??false,preview]);
    }
    deps.push({extracted,lookup:{calls,range:resolveRangeStrategy(cfg),current:val.currentVersion??null,skip:val.skipReason??null,warnings:val.warnings.length,updates}});
  }
  profiles.push({name:c.name,constraints:pkg?.extractedConstraints??null,constraintsVersioning:pkg?.constraintsVersioning??null,deps});
}
const attempt=fn=>{try{return fn()}catch(e){return {throws:e.constructor.name}}};
const controls=data.controls.map(c=>{
 const [current,next,strategy]=c;return [...c,attempt(()=>directive.isValid(current)),attempt(()=>directive.isVersion(current)),attempt(()=>directive.isSingleVersion(current)),
 attempt(()=>directive.matches(next,current)),attempt(()=>directive.isLessThanRange(next,current)),attempt(()=>directive.getNewValue({currentValue:current,currentVersion:current,newVersion:next,rangeStrategy:strategy})),
 attempt(()=>directive.minSatisfyingVersion(data.all,current)),attempt(()=>directive.getSatisfyingVersion(data.all,current))];
});
console.log(JSON.stringify({observed,profiles,controls}));
"""

def cases():
    all=[r[0] for r in RELEASES if not r[2]]
    early=all[:4];modern=all[:8]
    def make(name,version,*,strategy="auto",catalog=all,tool=None,manifest=None):
        if manifest is None:
            lines=["module example.invalid/inert","",f"go {version}"]
            if tool is not None:lines += [f"toolchain {tool}"]
            lines+=[""]
            manifest="\n".join(lines)
        return dict(name=name,manifest=manifest,strategy=strategy,catalog=catalog)
    return [
        make("early-bump", "1.16",strategy="bump",catalog=early),
        make("early-replace","1.16",strategy="replace",catalog=early),
        make("cross-120","1.19",strategy="bump",catalog=modern),
        make("modern-partial","1.20",strategy="bump",catalog=modern),
        make("modern-exact","1.21.2",strategy="bump",catalog=modern),
        make("modern-replace", "1.21.2",strategy="replace",catalog=modern),
        make("modern-auto","1.21.2",catalog=modern),
        make("major-bump","1.21.2",strategy="bump"),
        make("major-replace","1.21.2",strategy="replace"),
        make("missing-exact","1.21.9",strategy="bump",catalog=modern),
        make("missing-range","1.99",strategy="bump",catalog=modern),
        make("floor-and-toolchain","1.20",strategy="bump",catalog=modern,tool="go1.21.2"),
        make("toolchain-default","1.20",strategy="bump",catalog=modern,tool="default"),
        make("toolchain-partial","1.20",strategy="bump",catalog=modern,tool="go1.21"),
        make("invalid-floor","1.22.0rc1",strategy="bump",catalog=modern),
        make("comment-floor","1.20",strategy="bump",catalog=modern,manifest="module example.invalid/inert\n\ngo 1.20 // comment\n"),
        make("duplicate-floor","1.20",strategy="bump",catalog=modern,manifest="module example.invalid/inert\n\ngo 1.20\ngo 1.21\n"),
        make("crlf","1.20",strategy="bump",catalog=modern,manifest="module example.invalid/inert\r\n\r\ngo 1.20\r\n"),
        make("with-require","1.20",strategy="bump",catalog=modern,manifest="module example.invalid/inert\n\ngo 1.20\nrequire example.invalid/leaf v1.0.0\n"),
        make("floor-comment-toolchain","1.20",strategy="bump",catalog=modern,manifest="module example.invalid/inert\n\ngo 1.20\ntoolchain go1.21.2 // comment\n"),
    ]
def controls():
    return [
      ["1.16","1.19.5","bump"],["1.16","1.19.5","replace"],
      ["1.19","1.20.0","bump"],["1.19","1.20.0","replace"],
      ["1.20","1.20.5","bump"],["1.20","1.21.2","replace"],
      ["1.21.2","1.22.2","bump"],["1.21.2","1.22.2","replace"],
      ["1.21.2","2.0.0","replace"],["1.21.9","1.21.2","bump"],
      ["1.16","1.16.0","bump"],["1.16","1.16.0","widen"],
      ["0.1","0.2.0","replace"],["1","1.20.0","bump"],
      ["01.20","1.21.2","bump"],["1.20.0rc1","1.21.2","replace"],
    ]
def capture(root):
    verify(root)
    with TemporaryDirectory() as home:
        proc=subprocess.run(["node","--permission","--allow-fs-read=.",f"--allow-fs-read={home}",f"--allow-fs-write={home}","--input-type=module","-e",SOURCE],
            cwd=root,env={"PATH":os.environ["PATH"],"HOME":home,"LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true"},
            input=json.dumps(dict(body=BODY,registry=REGISTRY,endpoint=ENDPOINT,cases=cases(),controls=controls(),
                                  all=[r[0] for r in RELEASES if not r[2]])).encode(),capture_output=True,check=True,timeout=120)
    return load(proc.stdout)

def validate(result):
    require(set(result)=={"observed","profiles","controls"})
    expected_releases=[[v,day+"T00:00:00.000Z"] for v,day,future in RELEASES if not future]
    require(result["observed"]==dict(releases=expected_releases,homepage="https://go.dev/",
            sourceUrl="https://github.com/golang/go",routes=[ENDPOINT],keys=[[REGISTRY,True]]))
    target="1.22.2";major="2.0.0"
    lookup={
        "early-bump":[("1.16.0",[("1.19.5","1.19","minor")])],
        "early-replace":[("1.19.5",[])],
        "cross-120":[("1.19.5",[(target,target,"minor")])],
        "modern-partial":[("1.20.0",[(target,target,"minor")])],
        "modern-exact":[("1.21.2",[(target,target,"minor")])],
        "modern-replace":[("1.21.2",[])],"modern-auto":[("1.21.2",[])],
        "major-bump":[("1.21.2",[(target,target,"minor"),(major,major,"major")])],
        "major-replace":[("1.21.2",[(major,major,"major")])],
        "missing-exact":[(target,[])],"missing-range":[(None,[])],
        "floor-and-toolchain":[("1.20.0",[(target,target,"minor")]),("1.21.2",[(target,target,"minor")])],
        "toolchain-default":[("1.20.0",[(target,target,"minor")])],
        "toolchain-partial":[("1.20.0",[(target,target,"minor")])],
        "invalid-floor":[],"comment-floor":[],
        "duplicate-floor":[("1.20.0",[(target,target,"minor")]),("1.21.2",[(target,target,"minor")])],
        "crlf":[("1.20.0",[(target,target,"minor")])],
        "with-require":[("1.20.0",[(target,target,"minor")])],
        "floor-comment-toolchain":[("1.20.0",[(target,target,"minor")])],
    }
    require(len(result["profiles"])==len(cases())==20)
    for c,got in zip(cases(),result["profiles"]):
        require(got["name"]==c["name"])
        rows=[];constraints={};constraint_versioning={}
        lines=c["manifest"].splitlines(keepends=True)
        for line_no,line0 in enumerate(lines):
            line=line0.strip()
            if re.fullmatch(r"go \S+",line):
                current=line.split()[1];skip="invalid-version" if current=="1.22.0rc1" else None
                rows.append(dict(type="golang",name="go",packageName="go",source="golang-version",versioning="go-mod-directive",
                                 current=current,skip=skip,line=line_no,topic="go module directive"))
                constraints.setdefault("%goMod","<="+".".join(current.split(".")[:2])+".x")
                constraint_versioning["%goMod"]="semver-coerced"
            elif re.fullmatch(r"toolchain go\S+",line):
                current=line.split()[1][2:];skip=None if re.fullmatch(r"\d+\.\d+\.\d+",current) else "invalid-version"
                rows.append(dict(type="toolchain",name="go",packageName="go",source="golang-version",versioning=None,
                                 current=current,skip=skip,line=line_no,topic="go toolchain directive"))
                constraints.setdefault("golang",current)
            elif line.startswith("require example.invalid/leaf "):
                rows.append(dict(type="require",name="example.invalid/leaf",packageName="example.invalid/leaf",
                                 source="go",versioning=None,current="v1.0.0",skip=None,line=line_no,topic=None))
        require(got["constraints"]==(constraints or None) and got["constraintsVersioning"]==(constraint_versioning or None))
        require([r["extracted"] for r in got["deps"]]==rows)
        selected=iter(lookup[c["name"]])
        for row,observed in zip(rows,got["deps"]):
            if row["source"]!="golang-version" or row["skip"]:
                require(observed["lookup"] is None);continue
            current,updates=next(selected)
            expected=[]
            for version,value,kind in updates:
                mutated=c["manifest"].replace("\r\n","\n").split("\n")
                edit_line=mutated[row["line"]]
                new_line=edit_line.replace(row["current"],value,1)
                if kind=="major":new_line=new_line.replace("go","go/v"+version.split(".")[0])
                mutated[row["line"]]=new_line
                expected.append([version,value,kind,False,"\n".join(mutated)])
            require(observed["lookup"]==dict(calls=1,range="replace" if c["strategy"]=="auto" else c["strategy"],
                        current=current,skip="invalid-value" if current is None else None,warnings=0,updates=expected))
        require(next(selected,None) is None)
    require(len(result["controls"])==len(controls())==16)
    all_versions=[v for v,_,future in RELEASES if not future]
    def parts(v):return tuple(map(int,v.split(".")))
    for args,got in zip(controls(),result["controls"]):
        current,next_version,strategy=args
        valid=bool(re.fullmatch(r"\d+\.\d+(?:\.\d+)?",current))
        raw_parts=current.split(".")
        canonical_numeric=all(p.isdigit() and (len(p)==1 or not p.startswith("0")) for p in raw_parts)
        exact=canonical_numeric and len(raw_parts)==3
        if canonical_numeric:
            fields=parts(current);floor=fields+(0,)*(3-len(fields))
            ceiling=(floor[0]+1,0,0) if floor[0]>0 else (0,floor[1]+1,0)
            match=lambda v:floor<=parts(v)<ceiling
            matching=[v for v in all_versions if match(v)]
            matches=match(next_version);less=parts(next_version)<floor
        else:
            matching=[];matches=False;less={"throws":"TypeError"}
        if strategy=="bump":
            value=next_version if parts(next_version)>=(1,20,0) else ".".join(next_version.split(".")[:2])
        elif strategy=="replace" and not matches:value=next_version
        else:value=current
        expected=args+[valid,exact,exact,matches,less,value,matching[0] if matching else None,matching[-1] if matching else None]
        require(got==expected)

def canonical(x):
    return (json.dumps(x,sort_keys=True,separators=(",",":"))+"\n").encode()

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("root",type=Path);p.add_argument("--capture",type=Path);a=p.parse_args()
    try:
        result=capture(a.root.resolve(strict=True));validate(result)
        fixed=Path(__file__).resolve().parents[1]/"fixtures/go-directive-source.reference.json"
        require(canonical(result)==fixed.read_bytes())
        if a.capture:a.capture.write_bytes(canonical(result))
        print(json.dumps(dict(revision=REVISION,source_profiles=len(result["profiles"]),release_rows=len(result["observed"]["releases"]),
            extracted=sum(len(p["deps"]) for p in result["profiles"]),lookups=sum(d["lookup"] is not None for p in result["profiles"] for d in p["deps"]),
            source_updates=sum(len(d["lookup"]["updates"]) for p in result["profiles"] for d in p["deps"] if d["lookup"]),
            version_controls=len(result["controls"])),sort_keys=True))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):p.exit(1,"Fixed Go directive source comparison failed\n")
if __name__=="__main__":main()
