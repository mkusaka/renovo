"""Replay exact Maven literal source observations through native plan/patch.

The old supplied-label ordinary route is compared independently if provided.
No registry, solver, lockfile, tool runtime or project code is executed.
"""
import argparse
from copy import deepcopy
import json
from pathlib import Path

from compare import REVISION, load, require
from github_release_literal_native import command, sha
from groups_oracle import verify
from maven_literal_source import cases, ready, verify_rows, FILE
from maven_review_oracle import PACKAGE, reseal

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/maven-literal.reference.json"
SOURCE_SHA = "a67fe4e33c54423cc2bb95f3785272da6f6ac0890992cba235a75d90f6b2b060"


def request(c, body, *, legacy=False):
    value = deepcopy(c["request"])
    value["manifest"]["body"] = body
    reseal(value)
    t = value["trusted"]
    config=dict(versioning="maven",separateMajorMinor=False,
        minimumReleaseAge=f"{t['minimum_release_age_seconds']} seconds",
        minimumReleaseAgeBuffer=f"{t['minimum_release_age_buffer_seconds']} seconds",
        minimumReleaseAgeBehaviour="timestamp-required")
    q=dict(files={FILE:body},releases={},config=json.dumps(config,sort_keys=True),time=dict(now=t["now"]))
    if legacy:
        # Deliberately already filtered source labels, as in the existing
        # ordinary handoff. No claim that inventory performs POM lookup.
        key="maven:"+PACKAGE
        q["releases"][key]=[v for v,rejected,*_ in c["source"] if not rejected]
        q["time"]["published"]={key:{v:epoch for v,rejected,epoch,*_ in c["source"] if not rejected and epoch is not None}}
    else:
        q["maven_literal"]=value
    return q


def run_case(binary, c, *, legacy=False):
    before=c["request"]["manifest"]["body"]
    q=request(c,before,legacy=legacy)
    report, first=command(binary,["plan"],q)
    expected_warnings=["maven:org.example:fixture: missing release timestamp"] if c["label"]=="missing-required" else []
    require(report["schema"]==1 and report["dependencies"]==1 and report["warnings"]==expected_warnings)
    body=before; current=None; output=[first]
    if report["groups"]:
        (group,)=report["groups"];(job,)=group["jobs"];(update,)=job["updates"]
        require(group["checked_files"]==[FILE] and job["manager"]=="maven")
        require(update["dep"]==dict(file=FILE,manager="maven",datasource="maven",name=PACKAGE,current=c["current"]))
        current=update["next"]
        edit, patch=command(binary,["patch",group["name"]],q)
        require(list(edit)==[FILE] and edit[FILE]!=before)
        body=edit[FILE];output.append(patch)
    fresh, last=command(binary,["plan"],request(c,body,legacy=legacy))
    require(fresh["dependencies"]==1 and not fresh["groups"] and fresh["warnings"]==expected_warnings)
    output.append(last)
    return dict(selected=current,after=body,stdout_sha256=output)


def compare(binary, previous, root):
    verify(root)
    raw=REFERENCE.read_bytes(); require(sha(raw)==SOURCE_SHA)
    data=load(raw);require(data["revision"]==REVISION and data["cases"]==list(cases()))
    verify_rows(data["cases"],data["rows"])
    results=[]
    for c,source in zip(data["cases"],data["rows"],strict=True):
        actual=run_case(binary,c)
        require(actual["after"]==source["after"])
        expected=[u["value"] for u in ready(source["first"])]
        require(expected==([] if actual["selected"] is None else [actual["selected"]]))
        row=dict(label=c["label"],result=actual,pending_source_versions=[u["version"] for u in source["fresh"]["updates"] if u["pending"]])
        if previous:
            old=run_case(previous,c,legacy=True)
            require(run_case(binary,c,legacy=True)==old)
            row["legacy"]=old
        results.append(row)
    require(len(results)==12 and sum(len(x["result"]["stdout_sha256"]) for x in results)==31)
    return dict(schema=1,revision=REVISION,source_sha256=SOURCE_SHA,binary_sha256=sha(binary.read_bytes()),
        legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,rows=results,
        source_ready_update_differences=0,pending_reporting_checked=False,live_registry=False,tool_execution=False,lock_worker=False)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--binary",type=Path,required=True)
    p.add_argument("--legacy-binary",type=Path)
    a=p.parse_args();print(json.dumps(compare(a.binary.resolve(),a.legacy_binary.resolve() if a.legacy_binary else None,a.reference_root.resolve()),sort_keys=True))


if __name__=="__main__":main()
