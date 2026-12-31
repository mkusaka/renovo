"""Compare the actual pinned GitLab component source against strict native
read-only exact metadata/manifest review; no live registry or CI invocation."""
import argparse
import copy
from datetime import datetime
import hashlib
import json
from pathlib import Path
import subprocess
from compare import REVISION,load,require
from gitlab_component_source_oracle import REGISTRY,PROJECT,ENDPOINT,cases,tags,capture,validate,canonical
BASE="6"*40
NOW=1798711200

def packed(v):return json.dumps(v,sort_keys=True,separators=(",",":"),ensure_ascii=False)
def sha(s):return hashlib.sha256(s.encode()).hexdigest()
def seal(r):
    o=r["observation"];o["sha256"]=sha(o["body"])
    r["trusted"]["observation_sha256"]=sha(packed([o[k] for k in ("base","package","registry","endpoint","status","observed_at","complete","sha256")]))
    r["trusted"]["files_sha256"]=sha(packed(r["files"]));return r
def request(c):
    return seal(dict(schema=1,base=BASE,file=".gitlab-ci.yml",files={".gitlab-ci.yml":c["manifest"],"README.md":"inert\n"},
        observation=dict(base=BASE,package=PROJECT,registry=REGISTRY,endpoint=ENDPOINT,status=200,observed_at=NOW-60,
                         complete=True,body=packed([t for t in tags() if t["name"] in c["catalog"]])),
        trusted=dict(base=BASE,package=PROJECT,registry=REGISTRY,now=NOW,max_response_age_seconds=60,
                     minimum_release_age_seconds=0,minimum_release_age_buffer_seconds=0,range_strategy=c["strategy"],ignore_unstable=c["ignore"])))
def invoke(binary,r,ok=True):
    p=subprocess.run([binary,"inspect-gitlab-component"],input=packed(r).encode(),env={},capture_output=True,timeout=30)
    if not ok:
        require(p.returncode==1 and not p.stdout and p.stderr==b"renovo: invalid reviewed GitLab component metadata\n");return None
    require(p.returncode==0 and not p.stderr);out=load(p.stdout)
    require(not any(out[k] for k in ("actual_registry_verified","artifact_complete","component_runtime_verified","executable")))
    return out
def epoch(s):return int(datetime.fromisoformat(s.replace("Z","+00:00")).timestamp())
def native(binary,source):
    holds={"branch-main","coerced-current","registry-alias","digest-no-comment","digest-comment","flow","foreign","malformed","short-project","two-components"}
    admitted=proposals=held=0
    for c,p in zip(cases(),source["profiles"],strict=True):
        r=request(c)
        if c["name"] in holds:
            invoke(binary,r,False);held+=1;continue
        out=invoke(binary,r);admitted+=1
        lookup=p["lookup"];d=p["extracted"][0]
        require(out["scope_complete"] and out["response_fresh"] and out["component"]=="fixture-component")
        require([out["registry"],out["package"],out["datasource"],out["versioning"],out["dep_type"],out["current_value"]]==
                [REGISTRY,d["packageName"],d["datasource"],d["versioning"],d["depType"],d["currentValue"]])
        require([out["endpoint"],out["cache_key"],out["source_url"]]==[ENDPOINT,REGISTRY+":"+PROJECT+":tags:",REGISTRY+"/"+PROJECT])
        require([out["lookup_current"],out["skip_reason"],out["range_strategy"]]==[lookup["current"],lookup["skip"],lookup["range"]])
        require(out["files_sha256"]==r["trusted"]["files_sha256"] and out["observation_sha256"]==r["trusted"]["observation_sha256"])
        raw=json.loads(r["observation"]["body"])
        require([[t["raw_label"],t["digest"],t["published_at"]] for t in out["tags"]]==[[t["name"],t["commit"]["id"],epoch(t["commit"]["created_at"])] for t in raw])
        require([t["canonical_version"] for t in out["tags"]]==[None if t["name"].startswith("release-") else t["name"].removeprefix("v") for t in raw])
        require([[u["selected_version"],u["new_value"],u["update_type"],None,False,u["manifest_preview"]] for u in out["proposals"]]==lookup["updates"])
        for u in out["proposals"]:
            tag=next(t for t in raw if t["name"]==u["selected_version"])
            require(u["age_eligible"] and u["selected_digest"]==tag["commit"]["id"] and u["published_at"]==epoch(tag["commit"]["created_at"]))
            require(u["manifest_preview_sha256"]==sha(u["manifest_preview"]));proposals+=1
    base=request(next(c for c in cases() if c["name"]=="minor-v"));negative=[]
    def neg(f,refresh=True):
        q=copy.deepcopy(base);f(q);negative.append(seal(q) if refresh else q)
    for path in (".gitlab-ci.yaml","nested/.gitlab-ci.yml",".GITLAB-CI.YML","renovate.json","README.MD","component.yml"):
        neg(lambda q,path=path:q["files"].update({path:"inert\n"}))
    for value in ("v01.2","0.1.0","v9007199254740992","v1.2.3+build","release-1.2","V1.2","v1.2' # comment"):
        neg(lambda q,value=value:q["files"].update({".gitlab-ci.yml":q["files"][".gitlab-ci.yml"].replace("v1.2",value)}))
    for fields in ({"package":"team/other"},{"base":"7"*40},{"registry":REGISTRY+"/api/v4"},{"endpoint":ENDPOINT+"&page=2"},{"status":301},{"complete":False},{"observed_at":NOW+1}):
        neg(lambda q,fields=fields:q["observation"].update(fields))
    for text in ('[{"name":"v1.0.0","name":"v2.0.0","commit":{"id":"a","created_at":"2025-01-01T00:00:00Z"}}]',
                 '[["v1.0.0",{"id":"a","created_at":"2025-01-01T00:00:00Z"}]]',"[]"):
        neg(lambda q,text=text:q["observation"].update(body=text))
    def change_row(q,f):
        rows=json.loads(q["observation"]["body"]);f(rows);q["observation"]["body"]=packed(rows)
    for f in (lambda rows:rows[0]["commit"].update(created_at="2025-02-30T00:00:00Z"),
              lambda rows:rows[0]["commit"].update(created_at="2099-01-01T00:00:00Z"),
              lambda rows:rows[0]["commit"].update(id="0"*40),
              lambda rows:rows[0].update(name="V1.1.0"),
              lambda rows:rows.append(copy.deepcopy(rows[0])),
              lambda rows:rows.append(dict(**copy.deepcopy(rows[0])|{"name":"1.1.0"})),
              lambda rows:rows[0].update(unknown=True)):
        neg(lambda q,f=f:change_row(q,f))
    neg(lambda q:q["trusted"].update(range_strategy="widen"))
    neg(lambda q:q["trusted"].update(minimum_release_age_seconds=2**64-1,minimum_release_age_buffer_seconds=1))
    neg(lambda q:q["trusted"].update(observation_sha256="0"*64),False)
    neg(lambda q:q["files"].update({"README.md":"changed"}),False)
    for q in negative:invoke(binary,q,False)
    stale=copy.deepcopy(base);stale["trusted"]["max_response_age_seconds"]=59
    out=invoke(binary,stale);require(not out["response_fresh"] and not out["scope_complete"] and not out["proposals"] and out["skip_reason"]=="stale-observation")
    age=copy.deepcopy(base);age["trusted"]["minimum_release_age_seconds"]=NOW-epoch("2025-01-08T00:00:00Z")
    require(all(u["age_eligible"] for u in invoke(binary,age)["proposals"]))
    age["trusted"]["minimum_release_age_seconds"]+=1
    out=invoke(binary,age);require(not out["scope_complete"] and out["proposals"][-1]["manifest_preview"] is None and not out["proposals"][-1]["age_eligible"])
    return dict(native_profiles=admitted,exact_proposals=proposals,source_scope_holds=held,negative_controls=len(negative),freshness_age_controls=3)
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("root",type=Path);p.add_argument("--binary",type=Path,required=True);a=p.parse_args()
    try:
        x=capture(a.root.resolve(strict=True));validate(x);require(canonical(x)==(Path(__file__).resolve().parents[1]/"fixtures/gitlab-component-source.reference.json").read_bytes())
        print(packed(dict(revision=REVISION,source_profiles=25,source_proposals=26,**native(a.binary.resolve(strict=True),x))))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):p.exit(1,"Fixed GitLab component source/native comparison failed\n")
if __name__=="__main__":main()
