#!/usr/bin/env python3
"""Actual pinned GitLab CI component, partial versioning and tags source.
All tags/replies are inert local synthetic data. No GitLab client transport,
credentials, SCM writes, remote component execution or installation.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from compare import REVISION, load, require
from groups_oracle import verify

HOST="gitlab.example.invalid"
REGISTRY="https://"+HOST
PROJECT="team/project"
ENDPOINT=REGISTRY+"/api/v4/projects/team%2Fproject/repository/tags?per_page=100"
LABELS=["v1.1.0","v1.2.3","1.2.5","v1.3.0","1.3.1","v2.0.0","v2.1.0-rc.1","v2.1.0","release-2.0.0"]
def tags():
    return [dict(name=v,commit=dict(id=f"{i+1:040x}",created_at=f"2025-01-{i+1:02d}T00:00:00Z")) for i,v in enumerate(LABELS)]

SOURCE=r"""
import {readFileSync} from 'node:fs';
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig} from './lib/config/index.ts';
import {GitlabTagsDatasource} from './lib/modules/datasource/gitlab-tags/index.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {extractPackageFile} from './lib/modules/manager/gitlabci/extract.ts';
import {api as partial,parsePartialVersion} from './lib/modules/versioning/semver-partial/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
import {reset} from './lib/util/cache/memory/index.ts';
await init();GlobalConfig.set({localDir:process.env.HOME,platform:'gitlab',endpoint:dataPlaceholder()});
function dataPlaceholder(){return 'https://gitlab.example.invalid/api/v4'}
const data=JSON.parse(readFileSync(0,'utf8'));const routes=[],keys=[];
const ds=new GitlabTagsDatasource();
ds.cached=async(opts,cb)=>{keys.push([opts.key,opts.fallback,opts.public]);return await cb({});};
ds.http.getJson=async(url,options,schema)=>{routes.push([String(url),options.paginate??false]);
 if(String(url)!==data.endpoint)throw Error('unbound tag source endpoint');
 return {body:schema.parse(data.tags),headers:{}};
};
const a=await ds.getReleases({packageName:data.project,registryUrl:data.registry});
const b=await ds.getReleases({packageName:data.project,registryUrl:data.registry+'/api/v4'});
const projection=r=>({sourceUrl:r.sourceUrl,registryUrl:r.registryUrl,releases:r.releases.map(x=>[x.version,x.gitRef,x.newDigest,x.releaseTimestamp??null])});
const observed={primary:projection(a),apiAlias:projection(b),routes,keys};
const profiles=[];
for(const c of data.cases){
 reset();const pkg=extractPackageFile(c.manifest,'.gitlab-ci.yml',{registryAliases:c.aliases??{}});
 const extracted=[];for(const d of pkg?.deps??[]){normalizeDepNames(d);extracted.push({
 depName:d.depName,packageName:d.packageName,datasource:d.datasource,depType:d.depType,registryUrls:d.registryUrls??null,versioning:d.versioning??null,
 currentValue:d.currentValue??null,currentDigest:d.currentDigest??null,skip:d.skipReason??null,replaceString:d.replaceString??null,
 template:d.autoReplaceStringTemplate??null,digestPinningUnsupported:d.digestPinningUnsupported??false});}
 const dep=pkg?.deps[0];if(!c.lookup||!dep||dep.skipReason){profiles.push({name:c.name,extracted,lookup:null});continue;}
 if(pkg.deps.length!==1||dep.datasource!=='gitlab-tags'||dep.packageName!==data.project||dep.registryUrls?.[0]!==data.registry)throw Error('unexpected lookup scope');
 let calls=0;const digestCalls=[];
 const actual=getDatasourceFor('gitlab-tags');
 actual.getReleases=async(config)=>{calls++;if(config.packageName!==data.project)throw Error('wrong package');
 return {...a,releases:a.releases.filter(r=>c.catalog.includes(r.version))};};
 actual.getDigest=async(config,tag)=>{if(config.packageName!==data.project)throw Error('wrong digest package');
  digestCalls.push(tag??null);const row=a.releases.find(r=>r.version===tag);if(!row)throw Error('unbound digest request');return row.newDigest;
 };
 const config={...getManagerConfig(getConfig(),'gitlabci'),...dep,manager:'gitlabci',packageFile:'.gitlab-ci.yml',
  rangeStrategy:c.strategy,ignoreUnstable:c.ignore,pinDigests:false};
 const {err,val}=(await lookupUpdates(config)).unwrap();if(err||!val)throw Error('unexpected component lookup');
 const updates=[];for(const u of val.updates){
   let preview=null;try{preview=await doAutoReplace({...config,...u,depIndex:0},c.manifest,false);}catch{preview=null;}
   updates.push([u.newVersion,u.newValue,u.updateType,u.newDigest??null,u.isLockfileUpdate??false,preview]);
 }
 profiles.push({name:c.name,extracted,lookup:{calls,digestCalls,range:resolveRangeStrategy(config),current:val.currentVersion??null,skip:val.skipReason??null,warnings:val.warnings.length,updates}});
}
const controls=data.controls.map(c=>{
 const [current,next,strategy]=c;return [...c,partial.isValid(current),partial.isVersion(current),partial.isStable(current),partial.isSingleVersion(current),
 parsePartialVersion(current),partial.matches(next,current),partial.isLessThanRange(next,current),
 partial.getNewValue({currentValue:current,currentVersion:current,newVersion:next,rangeStrategy:strategy}),
 partial.minSatisfyingVersion([...data.versions],current),partial.getSatisfyingVersion([...data.versions],current)];
});
console.log(JSON.stringify({observed,profiles,controls}));
"""

def cases():
    def make(name,value,*,strategy="replace",ignore=True,catalog=LABELS,lookup=True,manifest=None,alias=None):
        if manifest is None:
            host="$CI_SERVER_HOST" if alias else HOST
            manifest=f"include:\n  - component: '{host}/{PROJECT}/fixture-component@{value}'\n    inputs:\n      stage: inert\n"
        return dict(name=name,manifest=manifest,strategy=strategy,ignore=ignore,catalog=catalog,lookup=lookup,aliases=alias or {})
    return [
       make("major-v","v1"),make("minor-v","v1.2"),make("major-plain","1"),make("minor-plain","1.2"),
       make("major-pin","v1",strategy="pin"),make("minor-pin","1.2",strategy="pin"),make("exact-v","v1.2.3"),
       make("exact-plain","1.2.5"),make("latest-replace","~latest"),make("latest-pin","~latest",strategy="pin"),
       make("latest-pin-pre-only","~latest",strategy="pin",catalog=LABELS[:-2],ignore=False),
       make("absent-partial","3"),make("absent-exact","1.2.4"),make("branch-main","main"),make("coerced-current","release-1.2"),
       make("exact-prerelease","v2.1.0-rc.1"),make("auto-partial","v1.2",strategy="auto"),
       make("registry-alias","v1.2",alias={"$CI_SERVER_HOST":HOST}),
       make("digest-no-comment","a"*40,lookup=False),
       make("digest-comment","a"*40,lookup=False,manifest=f"include:\n  - component: '{HOST}/{PROJECT}/fixture-component@{'a'*40}' # v1.2.3\n"),
       make("flow","v1.2",lookup=False,manifest=f"include: [{{component: '{HOST}/{PROJECT}/fixture-component@v1.2'}}]\n"),
       make("foreign","v1.2",lookup=False,manifest=f"include:\n  - component: other.example.invalid/{PROJECT}/fixture-component@v1.2\n"),
       make("malformed","unused",lookup=False,manifest=f"include:\n  - component: {HOST}/missing\n"),
       make("short-project","unused",lookup=False,manifest=f"include:\n  - component: {HOST}/team/fixture-component@1.2\n"),
       make("two-components","v1.2",lookup=False,manifest=f"include:\n  - component: {HOST}/{PROJECT}/first@v1.2\n  - component: {HOST}/{PROJECT}/second@v1\n"),
    ]
def controls():
    return [
      ["v1","v1.2.3","replace"],["v1","v2.0.0","replace"],["v1.2","v1.3.0","replace"],
      ["1.2","v1.2.3","replace"],["1.2","v1.3.0","replace"],["v1.2","1.2.5","pin"],
      ["~latest","v2.1.0-rc.1","replace"],["~latest","v2.1.0-rc.1","pin"],
      ["v1.2.3","1.2.5","replace"],["1.2.5","v1.3.0","replace"],
      ["v1.2","v1.2.3-alpha.1","replace"],["release-1.2","v1.3.0","replace"],
      ["main","v1.2.3","replace"],["v2.1.0-rc.1","v2.1.0","replace"],
      ["  v1.2  ","v2.0.0","replace"],["01.2","v2.0.0","replace"],
      ["1.2.3","v1.2.3+build","replace"],["3","v2.0.0","replace"],
    ]
def capture(root):
    verify(root)
    with TemporaryDirectory() as home:
        proc=subprocess.run(["node","--permission","--allow-fs-read=.",f"--allow-fs-read={home}",f"--allow-fs-write={home}","--input-type=module","-e",SOURCE],
         cwd=root,env={"PATH":os.environ["PATH"],"HOME":home,"LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true"},
         input=json.dumps(dict(registry=REGISTRY,project=PROJECT,endpoint=ENDPOINT,tags=tags(),cases=cases(),controls=controls(),versions=LABELS)).encode(),capture_output=True,check=True,timeout=120)
    return load(proc.stdout)
def validate(x):
    require(set(x)=={"observed","profiles","controls"})
    observed=dict(sourceUrl=REGISTRY+"/"+PROJECT,registryUrl=REGISTRY,
        releases=[[r["name"],r["name"],r["commit"]["id"],r["commit"]["created_at"].replace("Z",".000Z")] for r in tags()])
    require(x["observed"]==dict(primary=observed,apiAlias=observed,routes=[[ENDPOINT,True]]*2,
        keys=[[REGISTRY+":"+PROJECT+":tags:",True,False]]*2))
    choices={
      "major-v":("1.3.1",[("v2.1.0","v2","major")]),
      "minor-v":("1.2.5",[("1.3.1","v1.3","minor"),("v2.1.0","v2.1","major")]),
      "major-plain":("1.3.1",[("v2.1.0","2","major")]),
      "minor-plain":("1.2.5",[("1.3.1","1.3","minor"),("v2.1.0","2.1","major")]),
      "major-pin":("1.3.1",[("1.3.1","1.3.1","pin"),("v2.1.0","v2","major")]),
      "minor-pin":("1.2.5",[("1.2.5","1.2.5","pin"),("1.3.1","1.3","minor"),("v2.1.0","2.1","major")]),
      "exact-v":("v1.2.3",[("1.3.1","1.3.1","minor"),("v2.1.0","v2.1.0","major")]),
      "exact-plain":("1.2.5",[("1.3.1","1.3.1","minor"),("v2.1.0","v2.1.0","major")]),
      "latest-replace":("v2.1.0",[]),"latest-pin":("v2.1.0",[("v2.1.0","v2.1.0","pin")]),
      "latest-pin-pre-only":("v2.1.0-rc.1",[("v2.1.0-rc.1","v2.1.0-rc.1","pin")]),
      "absent-partial":(None,[]),"absent-exact":("1.2.4",[("1.3.1","1.3.1","minor"),("v2.1.0","v2.1.0","major")]),
      "branch-main":(None,[]),"coerced-current":("1.2.5",[("1.3.1","1.3","minor"),("v2.1.0","2.1","major")]),
      "exact-prerelease":("v2.1.0-rc.1",[("v2.1.0","v2.1.0","patch")]),
      "auto-partial":("1.2.5",[("1.3.1","v1.3","minor"),("v2.1.0","v2.1","major")]),
      "registry-alias":("1.2.5",[("1.3.1","v1.3","minor"),("v2.1.0","v2.1","major")]),
    }
    require(len(x["profiles"])==len(cases()))
    for c,p in zip(cases(),x["profiles"],strict=True):
        name=c["name"]; require(name==p["name"])
        count=0 if name in {"malformed","short-project"} else 2 if name=="two-components" else 1
        require(len(p["extracted"])==count)
        for d in p["extracted"]:
            require(all(d[k]==v for k,v in dict(depName=PROJECT,packageName=PROJECT,datasource="gitlab-tags",
                depType="repository",versioning="semver-partial",registryUrls=[("https://other.example.invalid" if name=="foreign" else REGISTRY)],
                digestPinningUnsupported=name=="flow").items()))
            if name in {"digest-no-comment","digest-comment"}:
                require(d["currentDigest"]=="a"*40)
                require(d["currentValue"]==(None if name=="digest-no-comment" else "v1.2.3"))
                require(d["skip"]==("unversioned-reference" if name=="digest-no-comment" else None))
            else:
                require(d["currentDigest"] is None and d["currentValue"] is not None and d["skip"] is None)
                require("@"+d["currentValue"] in c["manifest"])
            if name in {"flow","digest-no-comment"}:
                require(d["replaceString"] is None and d["template"] is None)
            else:
                require(d["replaceString"] in c["manifest"])
                require("{{newDigest}}" in d["template"] and "{{newValue}}" in d["template"])
        if name not in choices:
            require(p["lookup"] is None);continue
        current,selected=choices[name]
        updates=[]
        old=p["extracted"][0]["currentValue"]
        for target,value,kind in selected:
            require(c["manifest"].count("@"+old+"'")==1)
            updates.append([target,value,kind,None,False,c["manifest"].replace("@"+old+"'","@"+value+"'")])
        require(p["lookup"]==dict(calls=0 if name=="branch-main" else 1,digestCalls=[],range="pin" if c["strategy"]=="pin" else "replace",
            current=current,skip="invalid-value" if name in {"absent-partial","branch-main"} else None,warnings=0,updates=updates))
    # Expected values independently written from the pinned partial-version
    # range/precision semantics, including noncanonical source controls.
    expected=[
      [True,False,False,False,{"major":1},True,False,"v1","v1.1.0","1.3.1"],
      [True,False,False,False,{"major":1},False,False,"v2","v1.1.0","1.3.1"],
      [True,False,False,False,{"major":1,"minor":2},False,False,"v1.3","v1.2.3","1.2.5"],
      [True,False,False,False,{"major":1,"minor":2},True,False,"1.2","v1.2.3","1.2.5"],
      [True,False,False,False,{"major":1,"minor":2},False,False,"1.3","v1.2.3","1.2.5"],
      [True,False,False,False,{"major":1,"minor":2},True,False,"1.2.5","v1.2.3","1.2.5"],
      [True,False,False,False,None,True,False,"~latest","v1.1.0","v2.1.0"],
      [True,False,False,False,None,True,False,"v2.1.0-rc.1","v1.1.0","v2.1.0"],
      [True,True,True,True,None,False,False,"1.2.5","v1.2.3","v1.2.3"],
      [True,True,True,True,None,False,False,"v1.3.0","1.2.5","1.2.5"],
      [True,False,False,False,{"major":1,"minor":2},False,False,"v1.2","v1.2.3","1.2.5"],
      [True,False,False,False,None,False,False,"1.3","v1.2.3","1.2.5"],
      [False,False,False,False,None,False,False,"v1.2.3",None,None],
      [True,True,False,True,None,False,False,"v2.1.0","v2.1.0-rc.1","v2.1.0-rc.1"],
      [True,False,False,False,None,False,False,"  v2.0","v1.2.3","1.2.5"],
      [False,False,False,False,{"major":1,"minor":2},False,False,"v2.0.0",None,None],
      [True,True,True,True,None,True,False,"v1.2.3+build","v1.2.3","v1.2.3"],
      [True,False,False,False,{"major":3},False,True,"2",None,None],
    ]
    require(x["controls"]==[a+b for a,b in zip(controls(),expected,strict=True)])

def canonical(x):return (json.dumps(x,sort_keys=True,separators=(",",":"))+"\n").encode()
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("root",type=Path);p.add_argument("--capture",type=Path);a=p.parse_args()
    try:
        x=capture(a.root.resolve(strict=True));validate(x)
        fixed=Path(__file__).resolve().parents[1]/"fixtures/gitlab-component-source.reference.json"
        require(canonical(x)==fixed.read_bytes())
        if a.capture:a.capture.write_bytes(canonical(x))
        print(json.dumps(dict(revision=REVISION,profiles=len(x["profiles"]),release_rows=len(x["observed"]["primary"]["releases"]),
            extracted=sum(len(p["extracted"]) for p in x["profiles"]),lookups=sum(p["lookup"] is not None for p in x["profiles"]),
            source_calls=sum(p["lookup"]["calls"] for p in x["profiles"] if p["lookup"]),
            proposals=sum(len(p["lookup"]["updates"]) for p in x["profiles"] if p["lookup"]),controls=len(x["controls"])),sort_keys=True))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):p.exit(1,"Fixed GitLab component source comparison failed\n")
if __name__=="__main__":main()
