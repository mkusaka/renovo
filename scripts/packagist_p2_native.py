"""Replay ordinary pinned P2 exact literals and preserve legacy label route.

Uses fixed response files only; no registry, Composer, PHP, lock or runtime.
"""
import argparse
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from github_release_literal_native import command, sha
from groups_oracle import verify
from packagist_p2_source import ARCHIVES, FILE, NAME, REGISTRY, archive, cases, check, ready

ROOT=Path(__file__).resolve().parents[1]
REFERENCE=ROOT/"fixtures/packagist-p2.reference.json"
SOURCE_SHA="4858c1bc132ffd5d83195f5bd30d484d0299e3906aa02f12e75bef17fd31a655"


def request(c, body, pages, *, legacy=False):
    config=dict(c["config"],versioning="composer")
    q=dict(files={FILE:body},releases={},config=json.dumps(config,sort_keys=True),time=dict(now=c["now"]))
    if legacy:
        from datetime import datetime
        key="packagist:"+NAME
        rows=pages["mailchimp-api.json"]["packages"][NAME]
        q["releases"][key]=[r["version"].removeprefix('v') for r in rows if len(r["version"].split('.'))==3]
        q["time"]["published"]={key:{r["version"].removeprefix('v'):int(datetime.fromisoformat(r["time"]).timestamp()) for r in rows if len(r["version"].split('.'))==3}}
    else:
        q["packagist_p2"]=dict(observed_at=c["now"],query=dict(packageName=NAME,registryUrl=REGISTRY,
            packagesUrl=REGISTRY+"/packages.json",stableUrl=REGISTRY+f"/p2/{NAME}.json",devUrl=REGISTRY+f"/p2/{NAME}~dev.json"),
            registry_meta={"metadata-url":"/p2/%package%.json"},stable=pages["mailchimp-api.json"],dev=pages["mailchimp-api~dev.json"])
    return q


def cycle(binary,c,pages,*,legacy=False):
    before=c["manifest"];q=request(c,before,pages,legacy=legacy)
    first,plan=command(binary,["plan"],q);require(first["schema"]==1 and first["dependencies"]==1 and not first["warnings"])
    body=before;selected=None;output=[plan]
    if first["groups"]:
        (group,)=first["groups"];(job,)=group["jobs"];(update,)=job["updates"]
        require(group["checked_files"]==[FILE] and job["manager"]=="composer")
        require(update["dep"]==dict(file=FILE,manager="composer",datasource="packagist",name=NAME,current=c["current"]))
        selected=update["next"]
        edit,patch=command(binary,["patch",group["name"]],q);require(list(edit)==[FILE] and edit[FILE]!=before)
        body=edit[FILE];output.append(patch)
    fresh,last=command(binary,["plan"],request(c,body,pages,legacy=legacy))
    require(fresh["dependencies"]==1 and not fresh["groups"] and not fresh["warnings"]);output.append(last)
    return dict(selected=selected,after=body,stdout_sha256=output)


def inventory(binary, raw):
    out=[]
    for command_args in (["releases-for","packagist",NAME],["releases-for-plan","packagist",NAME]):
        result=subprocess.run([binary,*command_args],input=raw,capture_output=True,env={},timeout=30)
        out.append(dict(code=result.returncode,stdout_sha256=sha(result.stdout),stderr_sha256=sha(result.stderr)))
    return out


def compare(binary,previous,root):
    verify(root);pages=archive(root);raw=REFERENCE.read_bytes();require(sha(raw)==SOURCE_SHA)
    data=load(raw);require(data["revision"]==REVISION and data["cases"]==list(cases()));check(data["cases"],pages,data["rows"])
    results=[];inventories={}
    for filename,fixture in (("mailchimp-api.json","packagist-mailchimp-api.p2.json"),("mailchimp-api~dev.json","packagist-mailchimp-api-dev.p2.json")):
        body=(ROOT/"fixtures"/fixture).read_bytes();require(sha(body)==ARCHIVES[filename] and load(body)==pages[filename])
        if previous:
            old=inventory(previous,body);require(inventory(binary,body)==old);inventories[filename]=old
    for c,source in zip(data["cases"],data["rows"],strict=True):
        actual=cycle(binary,c,pages);expected=[u["value"] for u in ready(source["first"])]
        require(actual["after"]==source["after"] and expected==([] if actual["selected"] is None else [actual["selected"]]))
        row=dict(label=c["label"],result=actual,pending_source_versions=[u["version"] for u in source["fresh"]["updates"] if u["pending"]])
        if previous:
            old=cycle(previous,c,pages,legacy=True);require(cycle(binary,c,pages,legacy=True)==old);row["legacy"]=old
        results.append(row)
    require(len(results)==12 and sum(len(r["result"]["stdout_sha256"]) for r in results)==32)
    return dict(schema=1,revision=REVISION,source_sha256=SOURCE_SHA,binary_sha256=sha(binary.read_bytes()),legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,rows=results,paired_inventory=inventories,source_ready_update_differences=0,pending_reporting_checked=False,live_registry=False,tool_execution=False,lock_worker=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--reference-root",type=Path,required=True);p.add_argument("--binary",type=Path,required=True);p.add_argument("--legacy-binary",type=Path);a=p.parse_args()
    print(json.dumps(compare(a.binary.resolve(),a.legacy_binary.resolve() if a.legacy_binary else None,a.reference_root.resolve()),sort_keys=True))


if __name__=="__main__":main()
