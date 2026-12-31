"""Actual pinned source/native exact Typst review, explicit unsupported holds."""
import argparse,copy,hashlib,json,subprocess
from pathlib import Path
from compare import REVISION,load,require
from typst_coerced_source_oracle import REGISTRY,PACKAGE,cases,entries,capture,validate,canonical
BASE="6"*40
NOW=1798711200000
def packed(x):return json.dumps(x,sort_keys=True,separators=(",",":"),ensure_ascii=False)
def sha(s):return hashlib.sha256(s.encode()).hexdigest()
def seal(q):
    o=q["observation"];o["sha256"]=sha(o["body"])
    q["trusted"]["observation_sha256"]=sha(packed([o[k] for k in ("base","package","registry","complete","status","observed_at_millis","sha256")]))
    q["trusted"]["files_sha256"]=sha(packed(q["files"]));return q
def request(c):
    rows=entries();by={r["version"]:r for r in rows if r["name"]=="inert"}
    return seal(dict(schema=1,base=BASE,file="main.typ",files={"main.typ":c["manifest"],"README.md":"inert\n"},
      observation=dict(base=BASE,package=PACKAGE,registry=REGISTRY,status=200,complete=True,observed_at_millis=NOW-60000,
          body=packed([by[v] for v in c["catalog"]]+[r for r in rows if r["name"]!="inert"])),
      trusted=dict(base=BASE,package=PACKAGE,now_millis=NOW,max_response_age_millis=60000,minimum_release_age_millis=0,
          minimum_release_age_buffer_millis=0,ignore_unstable=c["ignore"],range_strategy="auto")))
def invoke(binary,q,ok=True):
    p=subprocess.run([binary,"inspect-typst-coerced"],input=packed(q).encode(),env={},capture_output=True,timeout=30)
    if not ok:require(p.returncode==1 and not p.stdout and p.stderr==b"renovo: invalid reviewed Typst package metadata\n");return None
    require(p.returncode==0 and not p.stderr);r=load(p.stdout)
    require(not any(r[k] for k in ("actual_registry_verified","artifact_complete","typst_runtime_verified","executable")));return r
def native(binary,source):
    accepted={"exact-canonical","exact-v-current","missing-exact","partial-major","partial-minor","preonly-ignore","preonly-allow","prefixed-target","plain-current-prefix-only","missing-partial"}
    profiles=held=updates=0
    for c,p in zip(cases(),source["profiles"],strict=True):
        q=request(c)
        if c["name"] not in accepted:invoke(binary,q,False);held+=1;continue
        out=invoke(binary,q);profiles+=1;lookup=p["lookup"];d=p["extracted"][0]
        require(out["scope_complete"] and out["response_fresh"] and out["unrelated_rows"]==2 and out["malformed_unrelated_rows"]==1)
        require([out["package"],out["dep_name"],out["datasource"],out["versioning"],out["registry"],out["source_url"],out["current_value"],out["lookup_current"],out["range_strategy"]]==
          [PACKAGE,d["depName"],"typst","semver-coerced",REGISTRY,"https://example.invalid/fixture/inert",d["currentValue"],lookup["current"],lookup["range"]])
        require(out["files_sha256"]==q["trusted"]["files_sha256"] and out["observation_sha256"]==q["trusted"]["observation_sha256"])
        rows=[r for r in json.loads(q["observation"]["body"]) if r["name"]=="inert"]
        require([[r["raw_label"],r["published_at_millis"],r["stable"]] for r in out["rows"]]==[[r["version"],r["updatedAt"],"-" not in r["version"]] for r in rows])
        require([[u["selected_version"],u["new_value"],u["update_type"],False,u["manifest_preview"]] for u in out["proposals"]]==lookup["updates"])
        for u in out["proposals"]:
            require(u["age_eligible"] and u["manifest_preview_sha256"]==sha(u["manifest_preview"]) and u["published_at_millis"]==next(r["updatedAt"] for r in rows if r["version"]==u["selected_version"]));updates+=1
    base=request(next(c for c in cases() if c["name"]=="exact-canonical"));negative=[]
    def neg(f,refresh=True):
        q=copy.deepcopy(base);f(q);negative.append(seal(q) if refresh else q)
    for path in ("extra.typ","nested/main.typ","Main.typ","README.MD","renovate.json"):
        neg(lambda q,path=path:q["files"].update({path:"inert\n"}))
    for fields in ({"package":"preview/other"},{"registry":REGISTRY+"?page=2"},{"complete":False},{"status":301},{"base":"7"*40},{"observed_at_millis":NOW+1}):
        neg(lambda q,fields=fields:q["observation"].update(fields))
    def change(q,f):
        rows=json.loads(q["observation"]["body"]);f(rows);q["observation"]["body"]=packed(rows)
    for f in (lambda r:r[0].update(version="1.2.3+build"),lambda r:r[0].update(repository="not-a-url"),
      lambda r:r[0].update(updatedAt=NOW+1),lambda r:r[0].update(updatedAt=946684800000),
      lambda r:r[0].update(version="01.2.3"),lambda r:r.append(copy.deepcopy(r[0])),
      lambda r:r.append(dict(**copy.deepcopy(r[0])|{"version":"v1.2.3"})),
      lambda r:r[2].update(repository="https://example.invalid/fixture/other"),
      lambda r:r.append({"version":"2.0.0"}),lambda r:r[0].update(unknown=True)):
        neg(lambda q,f=f:change(q,f))
    neg(lambda q:q["observation"].update(body='[{"name":"inert","name":"other"}]'))
    neg(lambda q:q["trusted"].update(range_strategy="widen"))
    neg(lambda q:q["trusted"].update(minimum_release_age_millis=2**64-1,minimum_release_age_buffer_millis=1))
    neg(lambda q:q["trusted"].update(observation_sha256="0"*64),False)
    neg(lambda q:q["files"].update({"README.md":"changed"}),False)
    for q in negative:invoke(binary,q,False)
    stale=copy.deepcopy(base);stale["trusted"]["max_response_age_millis"]=59999
    out=invoke(binary,stale);require(not out["response_fresh"] and not out["scope_complete"] and not out["proposals"])
    age=copy.deepcopy(base);latest=next(r["updatedAt"] for r in entries() if r["version"]=="2.1.0")
    age["trusted"]["minimum_release_age_millis"]=NOW-latest
    require(all(u["age_eligible"] for u in invoke(binary,age)["proposals"]))
    age["trusted"]["minimum_release_age_millis"]+=1
    out=invoke(binary,age);require(not out["scope_complete"] and not out["proposals"][-1]["age_eligible"] and out["proposals"][-1]["manifest_preview"] is None)
    return dict(admitted_native_profiles=profiles,source_scope_holds=held,source_native_exact_proposals=updates,negative_controls=len(negative),freshness_age_controls=3)
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("root",type=Path);p.add_argument("--binary",type=Path,required=True);a=p.parse_args()
    try:
        x=capture(a.root.resolve(strict=True));validate(x);require(canonical(x)==(Path(__file__).resolve().parents[1]/"fixtures/typst-coerced-source.reference.json").read_bytes())
        print(packed(dict(revision=REVISION,source_profiles=24,source_proposals=24,**native(a.binary.resolve(strict=True),x))))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):p.exit(1,"Fixed Typst source/native comparison failed\n")
if __name__=="__main__":main()
