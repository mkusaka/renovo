#!/usr/bin/env python3
"""Pinned actual EKS addon filter, datasource projection and versioning.

The SDK sender and cache are replaced by inert process-local functions before
use. No AWS client, credentials, registry HTTP, file mutation or addon
installation is invoked.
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

SOURCE = r"""
import {readFileSync} from 'node:fs';
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig} from './lib/config/index.ts';
import {AwsEKSAddonDataSource} from './lib/modules/datasource/aws-eks-addon/index.ts';
import {EksAddonsFilter} from './lib/modules/datasource/aws-eks-addon/schema.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {api as versioning} from './lib/modules/versioning/aws-eks-addon/index.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {reset} from './lib/util/cache/memory/index.ts';
await init();GlobalConfig.set({localDir:process.env.HOME});
const data=JSON.parse(readFileSync(0,'utf8'));
const profiles=[];
for(const c of data.cases) {
  const ds=new AwsEKSAddonDataSource();const routes=[],keys=[];
  ds.cached=async(opts,cb)=>{keys.push([opts.key,opts.fallback]);return await cb({});};
  ds.getClient=(filter)=>({send:async(cmd)=>{
    routes.push({name:cmd.constructor.name,input:cmd.input,filter});
    if(cmd.constructor.name!=='DescribeAddonVersionsCommand')throw Error('unexpected SDK operation');
    return structuredClone(c.response);
  }});
  const parsed=EksAddonsFilter.safeParse(c.serialized);
  const raw=await ds.getReleases({packageName:c.serialized});
  profiles.push({name:c.name,parsed:parsed.success?parsed.data:null,raw,routes,keys});
}
const lookups=[];
for(const c of data.lookups) {
  reset();const raw=profiles.find(x=>x.name===c.profile).raw;let calls=0;
  getDatasourceFor('aws-eks-addon').getReleases=async(config)=>{
    calls++;if(config.packageName!==data.cases.find(x=>x.name===c.profile).serialized)throw Error('wrong lookup identity');
    return structuredClone(raw);
  };
  const config={...getManagerConfig(getConfig(),'custom.regex'),manager:'custom.regex',
    packageFile:'fixture.tf',depName:'fixture-addon',packageName:data.cases.find(x=>x.name===c.profile).serialized,
    datasource:'aws-eks-addon',versioning:'aws-eks-addon',currentValue:c.current,
    rangeStrategy:c.strategy,separateMajorMinor:c.separateMajorMinor,separateMinorPatch:c.separateMinorPatch,
    pinDigests:false};
  const {err,val}=(await lookupUpdates(config)).unwrap();
  if(err||!val)throw Error('unexpected lookup');
  lookups.push({name:c.name,calls,range:resolveRangeStrategy(config),current:val.currentVersion??null,
    skip:val.skipReason??null,warnings:val.warnings.length,
    updates:val.updates.map(u=>[u.newVersion,u.newValue,u.updateType,u.isLockfileUpdate??false])});
}
const controls=data.controls.map(([a,b,currentValue,currentVersion])=>[a,b,currentValue,currentVersion,
  versioning.isVersion(a),versioning.isValid(a),versioning.isStable(a),versioning.isSingleVersion(a),
  versioning.isCompatible(a,b),versioning.getMajor(a),versioning.getMinor(a),versioning.getPatch(a),
  Math.sign(versioning.sortVersions(a,b)),versioning.matches(a,b),versioning.getNewValue({currentValue,currentVersion,newVersion:b})]);
console.log(JSON.stringify({profiles,lookups,controls}));
"""

def serialize(value):
    return json.dumps(value, separators=(",", ":"))

def row(value=None, compatibility=None):
    result = {}
    if value is not None:
        result["addonVersion"] = value
    if compatibility is not None:
        result["compatibilities"] = [
            {"clusterVersion": cluster, "defaultVersion": default}
            for cluster, default in compatibility
        ]
    return result

def case_inputs():
    rows = [
        row("v1.2.3-eksbuild.1", [("1.30", True)]),
        row("v1.2.3-eksbuild.10", [("1.30", False), ("1.31", True)]),
        row("v1.2.4-eksbuild.2", [("1.30", False)]),
        row("v1.3.0-eksbuild.1", [("1.30", True)]),
        row("v2.0.0-eksbuild.1", [("1.31", True)]),
        row("v1.3.1-eksbuild.1"),
        row("", [("1.30", True)]),
        row(),
    ]
    def response(items, name="fixture-addon", token=None):
        result = {"addons": [{"addonName": name, "addonVersions": items}]}
        if token is not None: result["nextToken"] = token
        return result
    def make(name, filter_value, reply=None):
        return dict(name=name, serialized=filter_value if isinstance(filter_value,str) else serialize(filter_value),
                    response=response(rows) if reply is None else reply)
    base = dict(addonName="fixture-addon")
    strict={**base,"kubernetesVersion":"1.30","region":"us-east-1"}
    strict_rows=[row(r["addonVersion"],[("1.30",i in {0,3,4})]) for i,r in enumerate(rows[:5])]
    return [
        make("all",base), make("cluster",{**base,"kubernetesVersion":"1.30"}),
        make("default",{**base,"kubernetesVersion":"1.30","default":True}),
        make("default-string",{**base,"default":"true"}),
        make("false",{**base,"default":False}),make("false-string",{**base,"default":"false"}),
        make("other-string",{**base,"default":"maybe"}),
        make("region-profile",{**base,"region":"inert-region","profile":"inert-profile","extra":"stripped"}),
        make("raw-spaces",'{"addonName": "fixture-addon"}'),
        make("build-only",base,response(rows[:2])),
        make("minor-and-build",base,response(rows[:4])),
        make("missing-current",base,response(rows[1:5])),
        make("unprefixed",base,response([row("1.2.3-eksbuild.1",[("1.30",True)]),rows[1]])),
        make("foreign",base,response(rows[:1],name="foreign-addon")),
        make("multiple",base,{"addons":[{"addonName":"fixture-addon","addonVersions":rows[:1]},{"addonName":"foreign-addon","addonVersions":rows[4:5]}]}),
        make("token",base,response(rows[:1],token="inert-unread-page")),
        make("empty",base,{"addons":[]}),make("missing-addons",base,{}),make("missing-versions",base,{"addons":[{"addonName":"fixture-addon"}]}),
        make("invalid-name",{"addonName":"Bad_Name"}),make("single-name",{"addonName":"a"}),
        make("missing-name",{"kubernetesVersion":"1.30"}),make("invalid-cluster",{**base,"kubernetesVersion":"1.30.1"}),
        make("invalid-default",{**base,"default":1}),make("invalid-json","not-json"),
        make("strict-cluster",strict,response(strict_rows)),
        make("strict-default",{**strict,"default":True},response(strict_rows)),
        make("strict-build-only",strict,response(strict_rows[:2])),
        make("strict-major-limit",strict,response(strict_rows[:1]+[row("v501.0.0-eksbuild.1",[("1.30",True)]),row("v502.0.0-eksbuild.1",[("1.30",True)])])),
        make("strict-missing-current",strict,response(strict_rows[1:])),
    ]

def lookup_inputs():
    def make(name, profile, current="v1.2.3-eksbuild.1", *, strategy="replace", split_patch=False, split_major=True):
        return dict(name=name,profile=profile,current=current,strategy=strategy,
                    separateMajorMinor=split_major,separateMinorPatch=split_patch)
    return [
        make("all","all"),make("default","default"),make("build-only","build-only"),
        make("build-only-no-v","build-only","1.2.3-eksbuild.1"),
        make("build-unprefixed","unprefixed","1.2.3-eksbuild.1"),
        make("split-patch","minor-and-build",split_patch=True),
        make("latest","all",split_major=False),
        make("absent-current","missing-current"),
        make("invalid-current","all","1.2.3"),
        make("empty-response","empty"),
        make("range-control","all",">=v1.2.3-eksbuild.1"),
        make("numeric-leading-zero","build-only","v01.2.3-eksbuild.01"),
        make("strict-all","strict-cluster"),make("strict-default","strict-default"),
        make("strict-split","strict-cluster",split_patch=True),
        make("strict-build","strict-build-only"),make("strict-no-v","strict-build-only","1.2.3-eksbuild.1"),
        make("strict-limit","strict-major-limit"),make("strict-absent","strict-missing-current"),
        make("strict-latest","strict-cluster",split_major=False),
    ]

def controls():
    a="v1.2.3-eksbuild.1";b="v1.2.3-eksbuild.10"
    return [
        [a,b,a,a],[b,a,b,b],[a,"1.2.3-eksbuild.1",a,a],
        ["1.2.3-eksbuild.1",b,"1.2.3-eksbuild.1",a],
        ["v01.02.03-eksbuild.001",a,a,a],[a,"v1.2.4-eksbuild.0",a,a],
        ["v1.2.4-eksbuild.0","v1.3.0-eksbuild.1",a,a],
        ["v1.3.0-eksbuild.1","v2.0.0-eksbuild.1",a,a],
        [">=v1.2.3-eksbuild.1",b,a,a],["=v1.2.3-eksbuild.1",a,a,a],
        ["v1.2.3",a,a,a],["v1.2.3-eksbuild.1 ","v1.2.3-eksbuild.1",a,a],
        ["V1.2.3-eksbuild.1",a,a,a],["v1.2.3-eksbuild.1-alpha",a,a,a],
        ["v1.2.3-eksbuild.9007199254740992","v1.2.3-eksbuild.9007199254740993",a,a],
        [a,"v1.2.3-eksbuild.1","1.2.3-eksbuild.1",a],
    ]

def capture(root):
    verify(root)
    with TemporaryDirectory() as home:
        proc=subprocess.run(
            ["node","--permission","--allow-fs-read=.",f"--allow-fs-read={home}",f"--allow-fs-write={home}","--input-type=module","-e",SOURCE],
            cwd=root,env={"PATH":os.environ["PATH"],"HOME":home,"LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true"},
            input=serialize(dict(cases=case_inputs(),lookups=lookup_inputs(),controls=controls())).encode(),
            capture_output=True,check=True,timeout=120)
    return load(proc.stdout)

def validate(result):
    require(set(result)=={"profiles","lookups","controls"})
    inputs=case_inputs()
    require(len(result["profiles"])==len(inputs)==30)
    invalid={"invalid-name","single-name","missing-name","invalid-cluster","invalid-default","invalid-json"}
    for c, got in zip(inputs,result["profiles"]):
        name=c["name"]
        if name in invalid:
            expected=dict(name=name,parsed=None,raw=None,routes=[],keys=[["getReleases:"+c["serialized"],True]])
        else:
            raw=json.loads(c["serialized"])
            f={k:v for k,v in raw.items() if k in {"addonName","kubernetesVersion","default","region","profile"}}
            if isinstance(f.get("default"),str):f["default"]=f["default"]=="true"
            releases=[]
            for addon in c["response"].get("addons",[]):
                for row in addon.get("addonVersions",[]):
                    label=row.get("addonVersion")
                    if not label:continue
                    comps=row.get("compatibilities")
                    default=bool(comps and any(x["defaultVersion"] for x in comps))
                    if f.get("default") and not default:continue
                    release=dict(version=label,default=default)
                    if comps is not None:release["compatibleWith"]=[x["clusterVersion"] for x in comps]
                    releases.append(release)
            sdk_input=dict(addonName=f["addonName"],maxResults=1)
            if "kubernetesVersion" in f:sdk_input["kubernetesVersion"]=f["kubernetesVersion"]
            expected=dict(name=name,parsed=f,raw={"releases":releases},
                          routes=[dict(name="DescribeAddonVersionsCommand",input=sdk_input,filter=f)],
                          keys=[["getReleases:"+c["serialized"],True]])
        require(got==expected)
    a="v1.2.3-eksbuild.1"; b="v1.2.3-eksbuild.10"; m="v1.3.0-eksbuild.1"; M="v2.0.0-eksbuild.1"
    def u(v, kind, value=None):return [v,value if value is not None else v,kind,False]
    expected_lookups={
        "all":(a,[u("v1.3.1-eksbuild.1","minor"),u(M,"major")]),
        "default":(a,[u(m,"minor"),u(M,"major")]),
        "build-only":(a,[u(b,"patch")]),
        "build-only-no-v":(a,[u(b,"patch",b[1:])]),
        "build-unprefixed":(a[1:],[u(b,"patch")]),
        "split-patch":(a,[u("v1.2.4-eksbuild.2","patch"),u(m,"minor")]),
        "latest":(a,[u(M,"major")]),
        "absent-current":(a,[u(m,"minor"),u(M,"major")]),
        "invalid-current":(None,[]),
        "empty-response":(None,[]),
        "range-control":(M,[]),
        "numeric-leading-zero":(a,[u(b,"patch")]),
        "strict-all":(a,[u(m,"minor"),u(M,"major")]),
        "strict-default":(a,[u(m,"minor"),u(M,"major")]),
        "strict-split":(a,[u("v1.2.4-eksbuild.2","patch"),u(m,"minor"),u(M,"major")]),
        "strict-build":(a,[u(b,"patch")]),"strict-no-v":(a,[u(b,"patch",b[1:])]),
        "strict-limit":(a,[u("v501.0.0-eksbuild.1","major")]),
        "strict-absent":(a,[u(m,"minor"),u(M,"major")]),
        "strict-latest":(a,[u(M,"major")]),
    }
    require(len(result["lookups"])==len(lookup_inputs())==20)
    for c,got in zip(lookup_inputs(),result["lookups"]):
        name=c["name"]; current,updates=expected_lookups[name]
        require(got==dict(name=name,calls=0 if name=="invalid-current" else 1,
                          current=current,range=None,skip="invalid-value" if name=="invalid-current" else None,
                          warnings=int(name=="empty-response"),updates=updates))
    def parsed(v):
        m=re.fullmatch(r"v?(\d+)\.(\d+)\.(\d+)-eksbuild\.(\d+)",v)
        return tuple(int(float(n)) for n in m.groups()) if m else None
    require(len(result["controls"])==len(controls())==16)
    for inputs,got in zip(controls(),result["controls"]):
        a,b,value,current=inputs; x,y=parsed(a),parsed(b)
        is_range=a.startswith((">=","=")) and parsed(a.lstrip(">=")) is not None
        is_version=x is not None
        expected=inputs+[is_version,is_version or is_range,is_version,is_version or is_range and a.startswith("="),
            is_version and y is not None,*(list(x[:3]) if x else [None,None,None]),
            ((x>y)-(x<y)) if x and y else 1,x is not None and x==y,
            b.removeprefix("v") if current=="v"+value else b]
        require(got==expected)

def canonical(result):
    return (json.dumps(result,sort_keys=True,separators=(",",":"))+"\n").encode()

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("root",type=Path);p.add_argument("--capture",type=Path);a=p.parse_args()
    try:
        result=capture(a.root.resolve(strict=True));validate(result)
        fixed=Path(__file__).resolve().parents[1]/"fixtures/eks-addon-source.reference.json"
        require(canonical(result)==fixed.read_bytes())
        if a.capture:a.capture.write_bytes(canonical(result))
        print(json.dumps(dict(revision=REVISION,profiles=len(result["profiles"]),
            mocked_sdk_calls=sum(len(x["routes"]) for x in result["profiles"]),
            lookup_cases=len(result["lookups"]),source_updates=sum(len(x["updates"]) for x in result["lookups"]),
            version_controls=len(result["controls"])),sort_keys=True))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):p.exit(1,"Fixed EKS addon source comparison failed\n")
if __name__=="__main__":main()
