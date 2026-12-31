#!/usr/bin/env python3
"""Actual fixed strict EKS source/native finite labels and denial controls."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import subprocess
from compare import REVISION, load, require
from eks_addon_source_oracle import case_inputs, lookup_inputs, capture, validate, canonical

BASE="5"*40
NOW=1798711200
OP="DescribeAddonVersions"

def packed(value):
    return json.dumps(value,sort_keys=True,separators=(",",":"),ensure_ascii=False)

def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()

def seal(r):
    o=r["observation"]
    o["sha256"]=digest(o["body"])
    r["trusted"]["observation_sha256"]=digest(packed([o[k] for k in
        ("base","serialized_filter","operation","observed_at","sha256")]))
    return r

def request(profile,current="v1.2.3-eksbuild.1",*,split_patch=False,split_major=True):
    f=profile["serialized"]
    return seal(dict(schema=1,base=BASE,serialized_filter=f,current_value=current,
        observation=dict(base=BASE,serialized_filter=f,operation=OP,observed_at=NOW-60,
                         body=packed(profile["response"])),
        trusted=dict(base=BASE,serialized_filter=f,current_value=current,now=NOW,
                     max_response_age_seconds=60,minimum_release_age_seconds=0,
                     minimum_release_age_buffer_seconds=0,timestamp_required=False,
                     separate_major_minor=split_major,separate_minor_patch=split_patch)))

def invoke(binary,r,ok=True):
    proc=subprocess.run([binary,"inspect-eks-addon-scope"],input=packed(r).encode(),
                        env={},capture_output=True,timeout=30)
    if not ok:
        require(proc.returncode==1 and not proc.stdout and proc.stderr==b"renovo: invalid reviewed EKS addon metadata\n")
        return None
    require(proc.returncode==0 and not proc.stderr)
    out=load(proc.stdout)
    require(not any(out[k] for k in ("full_config_supported","manifest_verified","actual_cluster_verified",
                                     "artifact_complete","executable","release_timestamp_observed")))
    return out

def native(binary,source):
    profiles={x["name"]:x for x in case_inputs()}
    captured={x["name"]:x for x in source["profiles"]}
    lookups={x["name"]:x for x in source["lookups"]}
    positives=updates=0
    for c in lookup_inputs():
        if not c["name"].startswith("strict-"):continue
        profile=profiles[c["profile"]];up=lookups[c["name"]];raw=captured[c["profile"]]
        req=request(profile,c["current"],split_patch=c["separateMinorPatch"],split_major=c["separateMajorMinor"])
        out=invoke(binary,req)
        require(out["projection_complete"] and out["response_fresh"] and out["cluster_scope_consistent"] and out["default_scope_consistent"])
        require(out["lookup_current"]==up["current"] and out["current_value"]==c["current"])
        require(out["source_cache_key"]==raw["keys"][0][0] and out["operation"]==OP and out["max_results"]==1)
        require(out["response_sha256"]==req["observation"]["sha256"] and out["observation_sha256"]==req["trusted"]["observation_sha256"])
        require(out["serialized_filter_sha256"]==digest(profile["serialized"]) and out["addon_name"]=="fixture-addon")
        require(out["kubernetes_version"]=="1.30" and out["region"]=="us-east-1")
        projection=[dict(version=r["version"],default=r["source_default"],compatibleWith=r["compatible_with"]) for r in out["rows"] if r["source_admitted"]]
        require(projection==raw["raw"]["releases"])
        proposals=[[r["selected_version"],r["new_value"],r["update_type"],False] for r in out["candidates"]]
        require(proposals==up["updates"])
        positives+=1;updates+=len(proposals)
    base=request(profiles["strict-cluster"])
    negatives=[]
    def neg(fn,refresh=True):
        r=copy.deepcopy(base);fn(r);negatives.append(seal(r) if refresh else r)
    def body(r,fn):
        value=json.loads(r["observation"]["body"]);fn(value);r["observation"]["body"]=packed(value)
    def filter_mut(r,fn):
        value=json.loads(r["serialized_filter"]);fn(value);text=packed(value)
        r["serialized_filter"]=text;r["trusted"]["serialized_filter"]=text;r["observation"]["serialized_filter"]=text
    for fields in ({"base":"6"*40},{"operation":"different"},{"observed_at":NOW+1},
                   {"serialized_filter":"{}"}):
        neg(lambda r,fields=fields:r["observation"].update(fields))
    for fields in ({"current_value":"1.2.3-eksbuild.1"},{"base":"6"*40},
                   {"serialized_filter":"{}"}):
        neg(lambda r,fields=fields:r["trusted"].update(fields))
    neg(lambda r:r["trusted"].update(observation_sha256="0"*64),False)
    neg(lambda r:r["observation"].update(body="{}"),False)
    neg(lambda r:r.update(base="0"*40))
    for val in ("v01.2.3-eksbuild.1","v1.2.3-eksbuild.9007199254740992",">=v1.2.3-eksbuild.1","v1.2.3"):
        def set_current(r,val=val):
            r["current_value"]=val;r["trusted"]["current_value"]=val
        neg(set_current)
    for fields in ({"profile":"inert"},{"addonName":"other"},{"region":"../wrong"},{"default":"true"},{"kubernetesVersion":"1.30.1"}):
        neg(lambda r,fields=fields:filter_mut(r,lambda v:v.update(fields)))
    neg(lambda r:filter_mut(r,lambda v:v.pop("region")))
    neg(lambda r:body(r,lambda v:v.update(nextToken="inert")))
    neg(lambda r:body(r,lambda v:v["addons"][0].update(addonName="foreign-addon")))
    neg(lambda r:body(r,lambda v:v["addons"].append(copy.deepcopy(v["addons"][0]))))
    neg(lambda r:body(r,lambda v:v["addons"][0]["addonVersions"].append(copy.deepcopy(v["addons"][0]["addonVersions"][0]))))
    neg(lambda r:body(r,lambda v:v["addons"][0]["addonVersions"][1].update(addonVersion="1.2.3-eksbuild.1")))
    neg(lambda r:body(r,lambda v:v["addons"][0]["addonVersions"][0]["compatibilities"].append({"clusterVersion":"1.30","defaultVersion":False})))
    neg(lambda r:r["observation"].update(body='{"addons":[],"addons":[]}'))
    neg(lambda r:r["trusted"].update(minimum_release_age_seconds=2**64-1,minimum_release_age_buffer_seconds=1))
    for r in negatives:invoke(binary,r,False)
    holds=[]
    def hold(fn):
        r=copy.deepcopy(base);fn(r);holds.append(invoke(binary,seal(r)))
    hold(lambda r:r["trusted"].update(max_response_age_seconds=59))
    hold(lambda r:r["trusted"].update(minimum_release_age_seconds=1))
    hold(lambda r:r["trusted"].update(timestamp_required=True))
    hold(lambda r:body(r,lambda v:v["addons"][0]["addonVersions"][1].update(compatibilities=[{"clusterVersion":"1.31","defaultVersion":True}])))
    hold(lambda r:body(r,lambda v:v["addons"][0]["addonVersions"][1].pop("compatibilities")))
    def wrong_default(r):
        filter_mut(r,lambda f:f.update(default=True))
        body(r,lambda v:v["addons"][0]["addonVersions"][1]["compatibilities"].append({"clusterVersion":"1.31","defaultVersion":True}))
    hold(wrong_default)
    require(all(not x["projection_complete"] and not x["candidates"] for x in holds))
    require(not holds[0]["response_fresh"] and any(r["status"]=="missing_timestamp" for r in holds[1]["rows"]))
    require(not holds[3]["cluster_scope_consistent"] and not holds[4]["cluster_scope_consistent"])
    require(holds[5]["cluster_scope_consistent"] and not holds[5]["default_scope_consistent"])
    return dict(native_strict_lookups=positives,native_exact_candidates=updates,negative_controls=len(negatives),scoped_holds=len(holds))

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("root",type=Path);p.add_argument("--binary",type=Path,required=True);a=p.parse_args()
    try:
        x=capture(a.root.resolve(strict=True));validate(x)
        fixed=Path(__file__).resolve().parents[1]/"fixtures/eks-addon-source.reference.json"
        require(canonical(x)==fixed.read_bytes())
        print(packed(dict(revision=REVISION,source_profiles=30,source_lookup_cases=20,source_updates=26,**native(a.binary.resolve(strict=True),x))))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):p.exit(1,"Fixed EKS addon source/native comparison failed\n")
if __name__=="__main__":main()
