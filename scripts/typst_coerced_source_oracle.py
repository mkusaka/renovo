#!/usr/bin/env python3
"""Actual pinned Typst manager/datasource and coerced SemVer source.
Only inert synthetic package index rows and in-memory imports are used.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from compare import REVISION,load,require
from groups_oracle import verify
REGISTRY="https://packages.typst.org/preview/index.json"
PACKAGE="preview/inert"
LABELS=["1.2.3","v1.2.4","1.3.0","1.3.1-beta.1","01.4.0","release-1.5.0","v2.0.0","2.1.0-rc.1","2.1.0","2.1.0+build"]
def entries():
    rows=[dict(name="inert",version=v,repository="https://example.invalid/fixture/inert",updatedAt=1735689600000+i*86400000) for i,v in enumerate(LABELS)]
    rows += [dict(name="other",version="9.0.0",repository="https://example.invalid/fixture/other",updatedAt=1735689600000),
        dict(name="invalid",version="",repository="not-a-url",updatedAt=1735689600000)]
    return rows
def cases():
    def make(name,current,*,ignore=True,catalog=None,manifest=None,lookup=True):
        if manifest is None:manifest=f'#import "@preview/inert:{current}": *\n#let text = "inert"\n'
        return dict(name=name,manifest=manifest,ignore=ignore,catalog=LABELS if catalog is None else catalog,lookup=lookup)
    canonical=["1.2.3","v1.2.4","1.3.0","v2.0.0","2.1.0"]
    return [
        make("exact-canonical","1.2.3",catalog=canonical),
        make("exact-v-current","v1.2.4",catalog=canonical),
        make("missing-exact","1.2.2",catalog=canonical),
        make("partial-major","1",catalog=canonical),
        make("partial-minor","1.2",catalog=canonical),
        make("leading-zero","01.2.3",catalog=canonical),
        make("coerced-name","release-1.2",catalog=canonical),
        make("range-like","^1.2.3",catalog=canonical),
        make("invalid","latest",catalog=canonical),
        make("raw-coerced-labels","1.2.3"),
        make("raw-ignore-false","1.2.3",ignore=False),
        make("raw-prerelease-current","1.3.1-beta.1"),
        make("raw-build-current","2.1.0+build"),
        make("preonly-ignore","1.2.3",catalog=["1.2.3","1.3.1-beta.1"]),
        make("preonly-allow","1.2.3",catalog=["1.2.3","1.3.1-beta.1"],ignore=False),
        make("prefixed-target","1.2.3",catalog=["1.2.3","v2.0.0"]),
        make("plain-current-prefix-only","1.2.4",catalog=["v1.2.4","v2.0.0"]),
        make("same-rank-order","1.2.3",catalog=["1.2.3","2.1.0+build","2.1.0"]),
        make("missing-partial","3",catalog=canonical),
        make("local","1.2.3",manifest='#import "@local/inert:1.2.3": *\n',lookup=False),
        make("foreign","1.2.3",manifest='#import "@external/inert:1.2.3": *\n',lookup=False),
        make("comments","1.2.3",manifest='// #import "@preview/inert:1.2.3": *\n/* #import "@preview/inert:1.3.0": * */\n#import "@preview/inert:1.2.4": *\n',lookup=False),
        make("dual","1.2.3",manifest='#import "@preview/inert:1.2.3": *\n#import "@preview/other:1.0.0": *\n',lookup=False),
        make("multiple-on-line","1.2.3",manifest='#import "@preview/inert:1.2.3": *; #import "@preview/inert:1.3.0": *\n',lookup=False),
    ]
def controls():
    return [["1.2.3","v1.2.4"],["1","v1.2.4"],["1.2","v1.2.4"],["01.2.3","1.2.3"],
            ["release-1.2","1.2.0"],["^1.2.3","1.2.3"],["v1.2.3","1.2.3"],["V1.2.3","1.2.3"],
            ["1.2.3-beta.1","1.2.3"],["1.2.3+build","1.2.3"],["1.2.3.4","1.2.3"],["1.2build","1.2.0"],
            ["latest","1.2.3"],["1.9999999999999999.0","1.2.3"],["0.2.0","0.3.0"],["17.04.0","17.4.0"],[" 1.2.3 ","v1.2.4"]]
SOURCE=r"""
import {readFileSync} from 'node:fs';
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig} from './lib/config/index.ts';
import {TypstDatasource} from './lib/modules/datasource/typst/index.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {extractPackageFile} from './lib/modules/manager/typst/extract.ts';
import {api as coerced} from './lib/modules/versioning/semver-coerced/index.ts';
import {Registry} from './lib/modules/datasource/typst/schema.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
import {reset} from './lib/util/cache/memory/index.ts';
await init();GlobalConfig.set({localDir:process.env.HOME});
const data=JSON.parse(readFileSync(0,'utf8'));
const ds=new TypstDatasource();
const parsed=Registry.parse(data.rows);
const routes=[];
ds.http.getJson=async(url,opts,schema)=>{routes.push(String(url));if(String(url)!==data.registry)throw Error('unbound index route');return{body:schema.parse(data.rows),headers:{}};};
const norm=r=>r?{registryUrl:r.registryUrl??null,sourceUrl:r.sourceUrl??null,releases:r.releases.map(v=>[v.version,v.releaseTimestamp??null])}:null;
const a=await ds.getReleases({packageName:data.package});
const local=await ds.getReleases({packageName:'local/inert'});
const unknown=await ds.getReleases({packageName:'preview/missing'});
const conflict=Registry.parse([...data.rows,{name:'inert',version:'3.0.0',repository:'https://example.invalid/fixture/other',updatedAt:1735689600000}]);
const observed={primary:norm(a),local:norm(local),unknown:norm(unknown),routes,
 parsedKeys:Object.keys(parsed),other:norm(parsed.other),conflictingSource:norm(conflict.inert),
 defaultVersioning:ds.defaultVersioning,customRegistry:ds.supportsCustomRegistry(data.package)};
const profiles=[];
for(const c of data.cases){
 reset();
 const pkg=extractPackageFile(c.manifest);
 const extracted=pkg.deps.map(d=>{normalizeDepNames(d);return{depName:d.depName??null,packageName:d.packageName,currentValue:d.currentValue,datasource:d.datasource,skip:d.skipReason??null};});
 const dep=pkg.deps[0];
 if(!c.lookup||!dep||dep.skipReason){profiles.push({name:c.name,extracted,lookup:null});continue;}
 if(pkg.deps.length!==1||dep.packageName!==data.package)throw Error('unexpected source scope');
 const actual=getDatasourceFor('typst');let calls=0;
 actual.getReleases=async(config)=>{calls++;if(config.packageName!==data.package)throw Error('unbound lookup package');return {...a,releases:c.catalog.map(label=>a.releases.find(r=>r.version===label))};};
 actual.getDigest=async()=>{throw Error('unexpected digest lookup');};
 const config={...getManagerConfig(getConfig(),'typst'),...dep,manager:'typst',packageFile:'main.typ',versioning:ds.defaultVersioning,
 ignoreUnstable:c.ignore,rangeStrategy:'auto'};
 const {err,val}=(await lookupUpdates(config)).unwrap();if(err||!val)throw Error('unexpected source lookup error');
 const updates=[];for(const u of val.updates){const preview=await doAutoReplace({...config,...u,depIndex:0},c.manifest,false);
 updates.push([u.newVersion,u.newValue,u.updateType,u.isLockfileUpdate??false,preview]);}
 profiles.push({name:c.name,extracted,lookup:{calls,range:resolveRangeStrategy(config),current:val.currentVersion??null,skip:val.skipReason??null,warnings:val.warnings.length,updates}});
}
const controls=data.controls.map(([a,b])=>[a,b,coerced.isValid(a),coerced.isVersion(a),coerced.isSingleVersion(a),coerced.isStable(a),
 [coerced.getMajor(a),coerced.getMinor(a),coerced.getPatch(a)],coerced.equals(a,b),coerced.isGreaterThan(a,b),coerced.isBreaking(b,a),coerced.getNewValue({currentVersion:a,currentValue:a,newVersion:b,rangeStrategy:'replace'})]);
const literalControls=[
 ['1.2.3','v1.2.3','v1.3.0'],
 ['1.2.3','1.2.3','v1.3.0'],
 ['v1.2.3','v1.2.3','1.3.0'],
 ['1.2','v1.2.4','v2.0.0']
].map(([currentValue,currentVersion,newVersion])=>[currentValue,currentVersion,newVersion,coerced.getNewValue({currentValue,currentVersion,newVersion,rangeStrategy:'replace'})]);
console.log(JSON.stringify({observed,profiles,controls,literalControls}));
"""
def capture(root):
    verify(root)
    with TemporaryDirectory() as home:
        p=subprocess.run(["node","--permission","--allow-fs-read=.",f"--allow-fs-read={home}",f"--allow-fs-write={home}","--input-type=module","-e",SOURCE],
            cwd=root,env={"PATH":os.environ["PATH"],"HOME":home,"LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true"},
            input=json.dumps(dict(registry=REGISTRY,package=PACKAGE,rows=entries(),cases=cases(),controls=controls())).encode(),
            capture_output=True,check=True,timeout=120)
    return load(p.stdout)
def validate(x):
    from datetime import datetime,timezone
    require(set(x)=={"observed","profiles","controls","literalControls"})
    def iso(ms):return datetime.fromtimestamp(ms/1000,timezone.utc).isoformat(timespec="milliseconds").replace("+00:00","Z")
    all_rows=[[r["version"],iso(r["updatedAt"])] for r in entries() if r["name"]=="inert"]
    source="https://example.invalid/fixture/inert";other="https://example.invalid/fixture/other"
    require(x["observed"]==dict(primary=dict(registryUrl=REGISTRY,sourceUrl=source,releases=all_rows),
       local=None,unknown=None,routes=[REGISTRY,REGISTRY],parsedKeys=["inert","other"],other=dict(registryUrl=None,sourceUrl=other,releases=[["9.0.0",iso(1735689600000)]]),
       conflictingSource=dict(registryUrl=None,sourceUrl=other,releases=all_rows+[["3.0.0",iso(1735689600000)]]),defaultVersioning="semver-coerced",customRegistry=False))
    standard=[("1.3.0","1.3.0","minor"),("2.1.0","2.1.0","major")]
    major=[standard[1]]
    raw=[("01.4.0","01.4.0","minor"),("2.1.0+build","2.1.0+build","major")]
    lookups={
      "exact-canonical":("1.2.3",standard),"exact-v-current":("v1.2.4",standard),
      "missing-exact":("1.2.2",standard),"partial-major":("1.3.0",major),"partial-minor":("v1.2.4",standard),
      "leading-zero":("01.2.3",standard),"coerced-name":("release-1.2",standard),"range-like":("1.3.0",major),
      "invalid":(None,[]),"raw-coerced-labels":("1.2.3",raw),
      "raw-ignore-false":("1.2.3",[("release-1.5.0","release-1.5.0","minor"),raw[1]]),
      "raw-prerelease-current":("1.3.1-beta.1",raw),"raw-build-current":("2.1.0+build",[]),
      "preonly-ignore":("1.2.3",[]),"preonly-allow":("1.2.3",[("1.3.1-beta.1","1.3.1-beta.1","minor")]),
      "prefixed-target":("1.2.3",[("v2.0.0","v2.0.0","major")]),
      "plain-current-prefix-only":("v1.2.4",[("v2.0.0","2.0.0","major")]),
      "same-rank-order":("1.2.3",major),"missing-partial":("3",[]),
    }
    require(len(cases())==len(x["profiles"]))
    for c,p in zip(cases(),x["profiles"],strict=True):
        name=c["name"];require(name==p["name"])
        if name=="local":expected=[("local/inert","local/inert","1.2.3","local")]
        elif name=="foreign":expected=[("external/inert","external/inert","1.2.3","unsupported")]
        elif name=="comments":expected=[("inert",PACKAGE,"1.2.4",None)]
        elif name=="dual":expected=[("inert",PACKAGE,"1.2.3",None),("other","preview/other","1.0.0",None)]
        elif name=="multiple-on-line":expected=[("inert",PACKAGE,"1.2.3",None),("inert",PACKAGE,"1.3.0",None)]
        else:expected=[("inert",PACKAGE,c["manifest"].split("@preview/inert:",1)[1].split('"',1)[0],None)]
        require(p["extracted"]==[dict(depName=dep,packageName=pkg,currentValue=raw,datasource="typst",skip=skip) for dep,pkg,raw,skip in expected])
        if not c["lookup"]:require(p["lookup"] is None);continue
        current,selected=lookups[name];old=expected[0][2];updates=[]
        for target,value,kind in selected:
            require(c["manifest"].count("@preview/inert:"+old+'"')==1)
            preview=c["manifest"].replace("@preview/inert:"+old+'"',"@preview/inert:"+value+'"')
            updates.append([target,value,kind,False,preview])
        require(p["lookup"]==dict(calls=int(name!="invalid"),range="replace",current=current,
            skip="invalid-value" if name=="invalid" else None,warnings=0,updates=updates))
    expected=[
       (True,True,True,[1,2,3],False,False),
       (True,True,True,[1,0,0],False,False),
       (True,True,True,[1,2,0],False,False),
       (True,True,True,[1,2,3],True,False),
       (True,False,False,[1,2,0],True,False),
       (True,False,False,[1,2,3],True,False),
       (True,True,True,[1,2,3],True,False),
       (True,False,False,[1,2,3],True,False),
       (True,True,False,[1,2,3],True,False),
       (True,True,True,[1,2,3],True,False),
       (True,True,False,[1,2,3],True,False),
       (True,True,False,[1,2,0],True,False),
       (False,False,False,[None,None,None],False,False),
       (False,False,False,[None,None,None],False,False),
       (True,True,True,[0,2,0],False,True),
       (True,True,True,[17,4,0],True,False),
       (True,False,False,[1,2,3],False,False),
    ]
    require(x["controls"]==[[a,b,valid,valid,single,stable,coords,eq,False,breaking,b] for (a,b),(valid,single,stable,coords,eq,breaking) in zip(controls(),expected,strict=True)])
    require(x["literalControls"]==[["1.2.3","v1.2.3","v1.3.0","1.3.0"],["1.2.3","1.2.3","v1.3.0","v1.3.0"],
        ["v1.2.3","v1.2.3","1.3.0","1.3.0"],["1.2","v1.2.4","v2.0.0","v2.0.0"]])

def canonical(x):return (json.dumps(x,sort_keys=True,separators=(",",":"))+"\n").encode()
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("root",type=Path);p.add_argument("--capture",type=Path);a=p.parse_args()
    try:
        x=capture(a.root.resolve(strict=True));validate(x)
        fixed=Path(__file__).resolve().parents[1]/"fixtures/typst-coerced-source.reference.json";require(canonical(x)==fixed.read_bytes())
        if a.capture:a.capture.write_bytes(canonical(x))
        print(json.dumps(dict(revision=REVISION,source_profiles=len(x["profiles"]),source_extract=sum(len(p["extracted"]) for p in x["profiles"]),
         lookup_invocations=sum(p["lookup"] is not None for p in x["profiles"]),source_calls=sum(p["lookup"]["calls"] for p in x["profiles"] if p["lookup"]),
         source_updates=sum(len(p["lookup"]["updates"]) for p in x["profiles"] if p["lookup"]),version_controls=len(x["controls"]),literal_controls=len(x["literalControls"])),sort_keys=True))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):p.exit(1,"Fixed Typst coerced source comparison failed\n")
if __name__=="__main__":main()
