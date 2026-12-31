#!/usr/bin/env python3
"""Finite pinned Swift lookup/versioning audit with synthetic tag metadata."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import load, require
from groups_oracle import verify

FORMS={
    "exact":'exact: "1.2.3"',
    "from":'from: "1.2.3"',
    "dotexact":'.exact("1.2.3")',
    "bounded":'"1.2.3"..<"1.4.0"',
    "from-zero":'from: "0.2.3"',
}
STRATEGIES=("auto","bump","widen","replace")
PROBE=r"""
import {readFileSync} from 'node:fs';
import {init} from './lib/logger/index.ts';
import {getConfig} from './lib/config/defaults.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {extractPackageFile} from './lib/modules/manager/swift/extract.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
await init();
GlobalConfig.set({localDir:process.env.HOME});
const rows=[];
for(const sample of JSON.parse(readFileSync(0,'utf8'))){
 reset();
 const deps=extractPackageFile(sample.manifest).deps;
 if(deps.length!==1)throw Error('unexpected extraction');
 const dep=deps[0];normalizeDepNames(dep);
 let requests=0;
 getDatasourceFor(dep.datasource).getReleases=async()=>{requests++;return {releases:sample.releases.map(version=>({version}))};};
 const config={...getConfig(),...dep,manager:'swift',versioning:'swift',rangeStrategy:sample.strategy,pinDigests:false};
 const {val,err}=(await lookupUpdates(config)).unwrap();
 if(err||!val||requests!==1||val.skipReason||val.warnings.length)throw Error('unexpected lookup');
 rows.push({label:sample.label,declared:dep.currentValue,strategy:sample.strategy,
            updates:val.updates.map(u=>[u.newVersion,u.newValue,u.updateType])});
}
console.log(JSON.stringify({rows}));
"""


def scenarios():
    for name,form in FORMS.items():
        for strategy in STRATEGIES:
            manifest=('import PackageDescription\nlet package = Package(\n'
                      'name: "Fixture", dependencies: [\n'
                      f'.package(url: "https://github.com/org/widget", {form}),\n])\n')
            releases=["0.2.3","0.2.4","0.3.0","1.0.0"] if name=="from-zero" else [
                "v1.2.3","v1.2.4","v1.3.0","v1.4.0","v2.0.0"]
            yield dict(label=name,manifest=manifest,releases=releases,strategy=strategy)


def expected():
    for sample in scenarios():
        label,strategy=sample["label"],sample["strategy"]
        if label in ("exact","dotexact"):
            declared="1.2.3"
            updates=[["v1.4.0","1.4.0","minor"],["v2.0.0","2.0.0","major"]]
        elif label=="bounded":
            declared=FORMS[label]
            updates=[["v2.0.0",'"1.2.3"..<"2.0.0"',"major"]]
        else:
            declared=FORMS[label]
            if label=="from-zero":
                updates=[["0.3.0",'from: "0.3.0"',"minor"],["1.0.0",'from: "1.0.0"',"major"]]
            else:
                updates=[["v1.4.0",'from: "1.4.0"',"minor"],["v2.0.0",'from: "2.0.0"',"major"]]
            if strategy in ("widen","replace"):
                updates=updates[-1:]
        yield dict(label=label,declared=declared,strategy=strategy,updates=updates)


def reference(root):
    verify(root)
    with TemporaryDirectory() as home:
        run=subprocess.run(["node","--permission","--allow-fs-read=.",
                            "--allow-fs-read="+home,"--input-type=module","-e",PROBE],
                           cwd=root,env={"PATH":os.environ["PATH"],"HOME":home,
                                         "LOG_LEVEL":"fatal","RENOVATE_X_IGNORE_RE2":"true"},
                           input=json.dumps(list(scenarios())).encode(),capture_output=True,check=True,timeout=120)
    result=load(run.stdout)
    require(result=={"rows":list(expected())})
    return result


def legacy(binary):
    metrics=dict(default_semantic_matches=0,unmodeled_declaration_forms=0,explicit_strategies_held=0)
    for sample,ref in zip(scenarios(),expected()):
        data=dict(files={"Package.swift":sample["manifest"]},
                  releases={"github-tags:org/widget":sample["releases"]})
        def call(config):
            return subprocess.run([binary,"plan"],env={},input=json.dumps(dict(data,config=json.dumps(config))).encode(),
                                  capture_output=True,timeout=30)
        if sample["strategy"]=="auto":
            run=call({})
            require(run.returncode==0 and not run.stderr)
            report=load(run.stdout)
            if sample["label"] in ("dotexact","bounded"):
                require(report["dependencies"]==0 and not report["groups"])
                metrics["unmodeled_declaration_forms"]+=1
            else:
                require(report["dependencies"]==1)
                observed=sorted(u["next"] for g in report["groups"] for job in g["jobs"] for u in job["updates"])
                require(observed==sorted(v.removeprefix("v") for v,_,_ in ref["updates"]))
                metrics["default_semantic_matches"]+=1
        if sample["label"] in ("exact","from","from-zero"):
            held=call({"rangeStrategy":sample["strategy"]})
            require(held.returncode==1 and not held.stdout)
            metrics["explicit_strategies_held"]+=1
    return metrics


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("root",type=Path)
    p.add_argument("--legacy-binary",type=Path)
    args=p.parse_args()
    try:
        result={"reference":reference(args.root.resolve(strict=True))}
        if args.legacy_binary:
            result["legacy"]=legacy(args.legacy_binary.resolve(strict=True))
        print(json.dumps(result,sort_keys=True))
    except (OSError,KeyError,TypeError,ValueError,subprocess.SubprocessError):
        p.exit(1,"Swift versioning reference audit failed\n")


if __name__=="__main__":
    main()
