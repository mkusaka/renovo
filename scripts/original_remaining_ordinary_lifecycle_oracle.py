"""Fixed Pi ordinary source candidates (Action/image metadata and Node range)."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
from best_practices_oracle import PI,equal
from compare import require
from original_source_internal_checks_oracle import fixtures,app_table,actual_source,checked
from original_app_internal_checks_oracle import snapshot,expected_review
from original_source_auto_rebase_oracle import evaluate,HEADS
from original_pure_actions_lifecycle_oracle import CAP_SHA,LITERAL_SHA

ROOT=Path(__file__).resolve().parents[1]
DATA=ROOT/"src/planner/operations/composite/original_remaining_ordinary_data.json"
DATA_SHA="3fd82ba70b56ffa964656ae1f578a816a53ed7b62b4029dcd626b4f7717bea47"


def select(source,app):
    scope,=[s for s in app["scopes"]if s["project"]==PI]
    cap=checked(ROOT/"fixtures/original-complete-tree-source/branch-capacity.reference.json",CAP_SHA)["projects"][PI]
    literal=checked(ROOT/"fixtures/original-complete-tree-source/literal-artifacts.reference.json.gz",LITERAL_SHA,True)["results"][PI]
    rows=[]
    for p in source["results"][PI]["branch_witness"]:
        if p["scenario"]=="common_currents":continue
        q,=[q for q in scope["scenarios"]if q["scenario"]==p["scenario"]]
        lr,=[q2 for q2 in literal["branch_witness"]if q2["scenario"]==p["scenario"]]
        cr,=[q2 for q2 in cap["cases"]if q2["scenario"]==p["scenario"]]
        for b in p["branches"]:
            engine=(len(b["members"])==1 and b["members"][0]["dep_type"]=="engines" and b["members"][0]["name"]=="node")
            if not(engine or b["name"] in("renovate/github-actions-non-major-updates","renovate/ghcr.io-zizmorcore-zizmor-2.x")):
                continue
            u,=[u for u in q["unrepresented"]if u["source_branch"]==b["name"]]
            boundary="runtime_tool_graph" if engine else "non_npm_worker"
            equal((u["reason"],u["member_count"],u["source_pending"]),(boundary,len(b["members"]),b["pending"]))
            lb,=[b2 for b2 in lr["source_literal_artifact_witness"]if b2["branch"]==b["name"]]
            require(lb["source_literal_sequence_complete"]and not lb["executable"])
            members=[]
            for m,st in zip(b["members"],lb["steps"],strict=True):
                equal((m["manager"],m["file"],m["name"],m["type"],m["value"],m["digest"]),(st["manager"],st["file"],st["name"],st["type"],st["new_value"],st["new_digest"]))
                equal(st["status"],"changed")
                o,=[o for o in p["observed"]if o["manager"]==m["manager"]and o["file"]==m["file"]and o["name"]==m["name"]and o["ordinal"]==st["dep_index"]]
                require(any((r["type"],r["value"],r["digest"],r["pending"],r["pending_versions"])==(m["type"],m["value"],m["digest"],m["pending"],m["pending_versions"])for r in o["updates"]))
                fs=[f for f in p["flattened"]if f["source_branch_name"]==b["name"]and all(f[k]==v for k,v in m.items())]
                require(fs and all((f["source_automerge"],f["source_platform_automerge"],f["source_automerge_type"])==(True,False,"pr")for f in fs))
                f=fs[0];changed,=[f for f in lb["changed_files"]if f["path"]==m["file"]]
                if m["datasource"]=="github-tags":
                    equal((m["manager"],m["dep_type"]),("github-actions","action"));require(m["digest"] and len(m["digest"])==40)
                    old=m["replace_string"];new=f"{m['name']}@{m['digest']} # {m['value']}"
                    literal_target=new
                elif m["datasource"]=="docker":
                    equal((m["manager"],m["dep_type"],m["name"],m["current_digest"]),("github-actions","uses-with","ghcr.io/zizmorcore/zizmor",None))
                    require(m["type"]in("major","minor")and m["digest"].startswith("sha256:"))
                    # Source literal is tag-only. Comparison identity also
                    # binds the independently observed candidate image digest.
                    old=m["current_value"];new=f"{m['value']}@{m['digest']}"
                    literal_target="version: "+m["value"]
                    equal(changed["contents"].count(literal_target),1)
                else:
                    equal((m["manager"],m["datasource"],m["dep_type"],m["name"],m["file"]),("npm","node-version","engines","node","package.json"))
                    old=m["current_value"];new=m["value"];literal_target=new
                    equal(json.loads(changed["contents"])["engines"]["node"],literal_target)
                members.append(dict(manager=m["manager"],datasource=m["datasource"],dep_type=m["dep_type"],kind=m["type"],file=m["file"],ordinal=st["dep_index"],
                    name=m["name"],current=m["current_value"],current_version=m["current_version"],current_digest=m["current_digest"],release=m["release"],target=m["value"],
                    digest=m["digest"],pending=m["pending"],pending_versions=m["pending_versions"],source_is_bump=m["source_is_bump"],
                    source_group_name=f["source_group_name"],source_group_slug=f["source_group_slug"],replace_string=m["replace_string"],
                    current_identity=old,next_identity=new,literal_target=literal_target))
            for (file,token),count in Counter((m["file"],m["literal_target"])for m in members if m["datasource"]=="github-tags").items():
                changed,=[f for f in lb["changed_files"]if f["path"]==file];equal(changed["contents"].count(token),count)
            cl,=[c for c in cr["rows"]if c["source_branch"]==b["name"]];equal(cl["ordinary_branch_limit"],10)
            rows.append(dict(source_observation_sha256=q["observation_sha256"],name=b["name"],pending=b["pending"],boundary=boundary,
                branch_limit=10,members=members))
    equal((len(rows),sum(len(r["members"])for r in rows),sum(r["pending"]for r in rows)),(5,25,1))
    return scope,rows


def checked_points(source,app):
    scope,rows=select(source,app);raw=DATA.read_bytes()
    equal(hashlib.sha256(raw).hexdigest(),DATA_SHA);equal(rows,json.loads(raw))
    return scope,rows


def group(row):
    return dict(name=row["name"],updates=[dict(dep=dict(current=m["current_identity"],datasource=m["datasource"],file=m["file"],manager=m["manager"],name=m["name"]),next=m["next_identity"])for m in row["members"]])


def native(binary,original,scope,rows):
    count=0
    for point in scope["scenarios"]:
        selected=[r for r in rows if r["source_observation_sha256"]==point["observation_sha256"]]
        if not selected:continue
        req=snapshot(original,scope,point,[{"group":group(r)}for r in selected])
        old=evaluate(binary,req);require(all(i["action"]=="hold_checks"for i in old["decisions"]))
        req["source_internal_checks"]["include_original_remaining_ordinary"]=True;req["source_group_merge_intents"]=True
        got=evaluate(binary,req);s=got["source_internal_checks_summary"]
        equal(s["source_remaining_ordinary"],dict(represented_groups=len(selected),represented_members=sum(len(r["members"])for r in selected),
            local_artifact_equivalent=False,actual_runtime_verified=False,actual_workflow_verified=False))
        equal(s["represented_app_groups"],len(point["groups"]));equal(len(s["unrepresented_source_branches"]),len(point["unrepresented"])-len(selected))
        available=2
        for r in selected:
            item,=[i for i in got["decisions"]if i["group"]==r["name"]]
            expected="hold_checks"if r["pending"] else "create"if available else "hold_quota"
            equal(item["action"],expected)
            if expected=="create":available-=1
            equal(item["source_internal_checks"],expected_review(point,r["pending"]))
            equal(item["merge_intent"],dict(status="disabled_by_trusted_policy",mode="renovo_managed_pr"))
            count+=1
        equal(got["dashboard_update"],None)
        if point["scenario"]=="mixed_age":
            r,=[r for r in selected if r["name"]=="renovate/github-actions-non-major-updates"]
            prev,=[r for r in rows if r["name"]=="renovate/github-actions-non-major-updates"and r["source_observation_sha256"]!=point["observation_sha256"]]
            req=snapshot(original,scope,point,[{"group":group(r)}],[dict(number=7,group=group(prev),head=HEADS[PI],bot_owned=True,manually_edited=False)])
            req["source_internal_checks"]["include_original_remaining_ordinary"]=True;req["source_group_merge_intents"]=True
            item,=evaluate(binary,req)["decisions"];equal(item["action"],"update");equal(item["source_internal_checks"],expected_review(point,False));count+=1
    return count


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--source-reference",action="store_true");p.add_argument("--binary",type=Path);a=p.parse_args()
    original,_,source=fixtures(a.reference_root);scope,rows=checked_points(source,app_table())
    print(json.dumps(dict(fixed_groups=len(rows),members=sum(len(r["members"])for r in rows),pending=sum(r["pending"]for r in rows),
        source_cases=actual_source(a.reference_root,[dict(name=r["source_observation_sha256"]+":"+r["name"],pending=r["pending"])for r in rows])if a.source_reference else None,
        native_cases=native(a.binary,original,scope,rows)if a.binary else None,external_operations=0,artifact_equivalent=False)))
if __name__=="__main__":main()
