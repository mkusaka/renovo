#!/usr/bin/env python3
"""Fixed actual Go directive source/native review with explicit unsafe-source holds."""
import argparse
import copy
from datetime import datetime
import hashlib
import json
from pathlib import Path
import subprocess
from compare import REVISION, load, require
from go_directive_source_oracle import REGISTRY,ENDPOINT,RELEASES,cases,history,capture,validate,canonical
BASE="6"*40
NOW=1798711200

def packed(v):return json.dumps(v,sort_keys=True,separators=(",",":"),ensure_ascii=False)
def sha(v):return hashlib.sha256(v.encode()).hexdigest()
def seal(r):
    o=r["observation"];o["sha256"]=sha(o["body"])
    r["trusted"]["observation_sha256"]=sha(packed([o[k] for k in ("base","package","registry","endpoint","status","observed_at","sha256")]))
    r["trusted"]["files_sha256"]=sha(packed(r["files"]));return r
def request(c):
    return seal(dict(schema=1,base=BASE,file="go.mod",files={"go.mod":c["manifest"],"README.md":"inert\n"},
        observation=dict(base=BASE,package="go",registry=REGISTRY,endpoint=ENDPOINT,status=200,observed_at=NOW-60,
                         body=history([r for r in RELEASES if r[0] in c["catalog"] or r[2]])),
        trusted=dict(base=BASE,package="go",now=NOW,max_response_age_seconds=60,
                     minimum_release_age_seconds=0,minimum_release_age_buffer_seconds=0,range_strategy=c["strategy"])))
def invoke(binary,r,ok=True):
    p=subprocess.run([binary,"inspect-go-module-directive"],input=packed(r).encode(),env={},capture_output=True,timeout=30)
    if not ok:require(p.returncode==1 and not p.stdout and p.stderr==b"renovo: invalid reviewed Go directive metadata\n");return None
    require(p.returncode==0 and not p.stderr);out=load(p.stdout)
    require(not any(out[k] for k in ("full_config_supported","artifact_complete","actual_runtime_verified","executable")));return out
def epoch(raw):return int(datetime.fromisoformat(raw+"T00:00:00+00:00").timestamp())
def native(binary,source):
    scope_holds={"toolchain-default","toolchain-partial","invalid-floor","comment-floor","duplicate-floor","floor-comment-toolchain"}
    passed=initial_holds=proposals=previews=major_holds=pair_holds=crlf=0
    for c,s in zip(cases(),source["profiles"]):
        r=request(c)
        if c["name"] in scope_holds:invoke(binary,r,False);initial_holds+=1;continue
        out=invoke(binary,r);passed+=1;require(out["response_fresh"] and out["filtered_future_records"]==2)
        require(out["cache_key"]==REGISTRY and out["endpoint"]==ENDPOINT and out["range_strategy"]==("replace" if c["strategy"]=="auto" else c["strategy"]))
        require(out["floor_constraint"]==s["constraints"]["%goMod"] and out["toolchain_constraint"]==s["constraints"].get("golang"))
        require(out["files_sha256"]==r["trusted"]["files_sha256"] and out["observation_sha256"]==r["trusted"]["observation_sha256"])
        expected=[d for d in s["deps"] if d["extracted"]["source"]=="golang-version"]
        require(len(out["lanes"])==len(expected))
        for d,l in zip(expected,out["lanes"]):
            ext=d["extracted"];lookup=d["lookup"]
            require([l["dep_name"],l["datasource"],l["dep_type"],l["current_value"]]==[ext["name"],ext["source"],ext["type"],ext["current"]])
            require(l["versioning"]==(ext["versioning"] or "semver") and l["lookup_current"]==lookup["current"] and l["skip_reason"]==lookup["skip"])
            require({x["version"]:x["published_at"] for x in l["rows"]}=={v:epoch(day) for v,day,future in RELEASES if v in c["catalog"] and not future})
            actual=l["proposals"];require([[x["selected_version"],x["new_value"],x["update_type"],False] for x in actual]==[u[:4] for u in lookup["updates"]])
            for a,u in zip(actual,lookup["updates"]):
                proposals+=1
                if a["update_type"]=="major":
                    require(a["source_scope"]=="source_major_rewrite_held" and a["manifest_preview"] is None and "go/v2" in u[4]);major_holds+=1
                elif c["name"]=="floor-and-toolchain" and l["dep_type"]=="golang":
                    require(a["source_scope"]=="separate_toolchain_below_proposed_floor" and a["manifest_preview"] is None);pair_holds+=1
                else:
                    require(a["source_scope"]=="exact_span_read_only" and a["non_target_bytes_preserved"])
                    text=a["manifest_preview"];require(a["manifest_preview_sha256"]==sha(text))
                    if c["name"]=="crlf":
                        require(out["source_crlf_normalization_boundary"] and text.replace("\r\n","\n")==u[4] and "\r\n" in text);crlf+=1
                    else:require(text==u[4])
                    previews+=1
        require(out["scope_complete"]==(not any(not l["scope_complete"] for l in out["lanes"])))
    base=request(next(c for c in cases() if c["name"]=="modern-exact"));negative=[]
    def neg(f,refresh=True):
        r=copy.deepcopy(base);f(r);negative.append(seal(r) if refresh else r)
    for path in ("go.work","nested/go.mod","Go.Mod","vendor/inert","nested/go.sum",".go-version","README.MD"):
        neg(lambda r,path=path:r["files"].update({path:"inert"}))
    for text in ("module example.invalid/inert\ngo 1.20\ngo 1.21\n","module example.invalid/inert\ngo 01.20\n",
                 "module example.invalid/inert\ngo 2.0\n","module example.invalid/inert\ngo 1.20\ntoolchain go1.19.0\n",
                 "module example.invalid/inert\ngo 1.20\ngo 1.20 // comment\n","module example.invalid/inert\ngo 1.20\nreplace example.invalid/leaf => ../leaf\n"):
        neg(lambda r,text=text:r["files"].update({"go.mod":text}))
    for fields in ({"package":"other"},{"base":"7"*40},{"registry":REGISTRY+"/other"},{"endpoint":ENDPOINT+"?q=go"},
                   {"status":301},{"observed_at":NOW+1}):neg(lambda r,fields=fields:r["observation"].update(fields))
    for fn in (
        lambda r:r["observation"].update(body=r["observation"]["body"].replace("Date{2021, 2, 16}","Date{2021, 2, 30}")),
        lambda r:r["observation"].update(body=r["observation"]["body"].replace("Version{1, 16, 4}","Version{1, 16, 0}")),
        lambda r:r["observation"].update(body=r["observation"]["body"].replace("\t\tDate:","\t\tUnknownDate:",1)),
        lambda r:r["observation"].update(body=r["observation"]["body"]+"unbound trailing data\n"),
        lambda r:r["trusted"].update(range_strategy="widen"),
        lambda r:r["trusted"].update(minimum_release_age_seconds=2**64-1,minimum_release_age_buffer_seconds=1),
    ):neg(fn)
    neg(lambda r:r["trusted"].update(observation_sha256="0"*64),False)
    neg(lambda r:r["files"].update({"README.md":"changed"}),False)
    for r in negative:invoke(binary,r,False)
    stale=copy.deepcopy(base);stale["trusted"]["max_response_age_seconds"]=59
    out=invoke(binary,stale);require(not out["response_fresh"] and not out["scope_complete"] and not out["lanes"][0]["proposals"])
    age=copy.deepcopy(base);age["trusted"]["minimum_release_age_seconds"]=NOW-epoch("2024-04-03")
    require(invoke(binary,age)["lanes"][0]["proposals"])
    age["trusted"]["minimum_release_age_seconds"]+=1;out=invoke(binary,age)
    require(not out["scope_complete"] and not out["lanes"][0]["proposals"])
    sum_owned=copy.deepcopy(base);sum_owned["files"]["go.sum"]="inert\n";seal(sum_owned)
    require(invoke(binary,sum_owned)["current_go_sum_present"])
    return dict(native_profiles=passed,source_scope_holds=initial_holds,native_proposals=proposals,native_exact_previews=previews,
                source_major_rewrite_holds=major_holds,separate_toolchain_holds=pair_holds,crlf_exact_span=crlf,negative_controls=len(negative),age_scope_controls=4)
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("root",type=Path);p.add_argument("--binary",type=Path,required=True);a=p.parse_args()
    try:
        x=capture(a.root.resolve(strict=True));validate(x);require(canonical(x)==(Path(__file__).resolve().parents[1]/"fixtures/go-directive-source.reference.json").read_bytes())
        print(packed(dict(revision=REVISION,source_profiles=20,source_updates=16,**native(a.binary.resolve(strict=True),x))))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):p.exit(1,"Fixed Go directive source/native comparison failed\n")
if __name__=="__main__":main()
