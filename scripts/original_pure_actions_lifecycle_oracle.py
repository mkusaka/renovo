"""Exact fixed pure Actions occurrence receipt into ordinary lifecycle intent."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
from best_practices_oracle import PI, equal
from compare import require
from original_source_internal_checks_oracle import fixtures, app_table, actual_source, checked
from original_app_internal_checks_oracle import snapshot, expected_review
from original_source_auto_rebase_oracle import evaluate

ROOT=Path(__file__).resolve().parents[1]
DATA_SHA="0768ea12f62e6c2971470884d8e2349be69a39c1c447cbe359083f2805f55e55"
CAP_SHA="6dff134c1c46ffc6b9a40ee4445ca4aee5b66a122aee1e090d3fec2fbfb01cca"
LITERAL_SHA="2c10e4b2cf0664efda6cc8df2f050e9b8e26544441a7f6ccc84cd0e5e1fdd85f"


def checked_points(source, app):
    cap=checked(ROOT/"fixtures/original-complete-tree-source/branch-capacity.reference.json",CAP_SHA)["projects"]
    literal=checked(ROOT/"fixtures/original-complete-tree-source/literal-artifacts.reference.json.gz",LITERAL_SHA,True)["results"]
    rows=[]
    for scope in app["scopes"]:
        project=scope["project"]
        for p in source["results"][project]["branch_witness"]:
            q,=[q for q in scope["scenarios"] if q["scenario"]==p["scenario"]]
            cl,=[r for r in cap[project]["cases"] if r["scenario"]==p["scenario"]]
            lr,=[r for r in literal[project]["branch_witness"] if r["scenario"]==p["scenario"]]
            for b in p["branches"]:
                if not b["members"] or not all(m["manager"]=="github-actions" and m["datasource"]=="github-tags" and m["dep_type"]=="action" for m in b["members"]):
                    continue
                u,=[u for u in q["unrepresented"] if u["source_branch"]==b["name"]]
                equal((u["reason"],u["member_count"],u["source_pending"]),("non_npm_worker",len(b["members"]),b["pending"]))
                lb,=[r for r in lr["source_literal_artifact_witness"] if r["branch"]==b["name"]]
                require(lb["source_literal_sequence_complete"] and not lb["executable"])
                members=[]
                for m,st in zip(b["members"],lb["steps"],strict=True):
                    equal((m["file"],m["name"],m["value"],m["digest"],m["type"]),
                          (st["file"],st["name"],st["new_value"],st["new_digest"],"major"))
                    equal(st["status"],"changed")
                    o,=[o for o in p["observed"] if o["manager"]=="github-actions" and o["file"]==m["file"] and o["name"]==m["name"] and o["ordinal"]==st["dep_index"]]
                    equal(o["source_current"],m["current_value"])
                    required=[u for u in o["updates"] if (u["type"],u["value"],u["digest"],u["pending"])==("major",m["value"],m["digest"],m["pending"])]
                    equal(len(required),1)
                    fs=[f for f in p["flattened"] if f["source_branch_name"]==b["name"] and all(f[k]==v for k,v in m.items())]
                    require(fs and all((f["source_automerge"],f["source_platform_automerge"],f["source_automerge_type"])==(b["auto"],b["platform"],b["mode"]) for f in fs))
                    members.append(dict(file=m["file"],ordinal=st["dep_index"],name=m["name"],current=m["current_value"],current_version=m["current_version"],
                        current_digest=m["current_digest"],release=m["release"],target=m["value"],digest=m["digest"],pending=m["pending"],
                        pending_versions=m["pending_versions"],old_literal=m["replace_string"],new_literal=f"{m['name']}@{m['digest']} # {m['value']}"))
                for (file,token),count in Counter((m["file"],m["new_literal"]) for m in members).items():
                    f,=[f for f in lb["changed_files"] if f["path"]==file]
                    equal(f["contents"].count(token),count)
                limit,=[r for r in cl["rows"] if r["source_branch"]==b["name"]]
                rows.append(dict(source_observation_sha256=q["observation_sha256"],name=b["name"],pending=b["pending"],automerge=b["auto"],
                    platform=b["platform"],pr=b["mode"]=="pr",branch_limit=limit["ordinary_branch_limit"],members=members))
    equal((len(rows),sum(len(r["members"])for r in rows),sum(r["pending"]for r in rows)),(10,24,2))
    raw=(ROOT/"src/planner/operations/composite/original_pure_actions_data.json").read_bytes()
    equal(hashlib.sha256(raw).hexdigest(),DATA_SHA);equal(rows,json.loads(raw))
    return rows


def group(row):
    return dict(name=row["name"],updates=[dict(dep=dict(current=m["old_literal"],datasource="github-tags",file=m["file"],manager="github-actions",name=m["name"]),
        next=m["new_literal"])for m in row["members"]])


def native(binary, original, app, rows):
    checked=0
    for scope in app["scopes"]:
        for point in scope["scenarios"]:
            selected=[r for r in rows if r["source_observation_sha256"]==point["observation_sha256"]]
            if not selected:continue
            req=snapshot(original,scope,point,[{"group":group(r)}for r in selected])
            old=evaluate(binary,req)
            require(all(r["action"]=="hold_checks" for r in old["decisions"]))
            req["source_internal_checks"]["include_original_pure_actions"]=True
            req["source_group_merge_intents"]=True
            actual=evaluate(binary,req)
            summary=actual["source_internal_checks_summary"]
            equal(summary["source_pure_actions"],dict(represented_groups=len(selected),represented_occurrences=sum(len(r["members"])for r in selected),
                local_artifact_equivalent=False,actual_workflow_verified=False))
            equal(summary["represented_app_groups"],len(point["groups"]))
            equal(len(summary["unrepresented_source_branches"]),len(point["unrepresented"])-len(selected))
            available=2 if scope["project"]==PI else len(selected)
            equal(len(actual["decisions"]),len(selected))
            for r in selected:
                item,=[i for i in actual["decisions"] if i["group"]==r["name"]]
                equal(item["source_internal_checks"],expected_review(point,r["pending"]))
                expected="hold_checks" if r["pending"] else "create" if available else "hold_quota"
                equal(item["action"],expected)
                if expected=="create":available-=1
                equal(item["merge_intent"],dict(status="disabled_by_trusted_policy",mode="renovo_managed_pr")if r["automerge"] else dict(status="member_opt_out",mode=None))
                checked+=1
            equal(actual["dashboard_update"],None)
    return checked


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--source-reference",action="store_true")
    p.add_argument("--binary",type=Path)
    a=p.parse_args();original,_,source=fixtures(a.reference_root);app=app_table();rows=checked_points(source,app)
    source_cases=[dict(name=r["source_observation_sha256"]+":"+r["name"],pending=r["pending"])for r in rows]
    print(json.dumps(dict(fixed_groups=len(rows),occurrences=sum(len(r["members"])for r in rows),
        source_cases=actual_source(a.reference_root,source_cases)if a.source_reference else None,
        native_groups=native(a.binary,original,app,rows)if a.binary else None,external_operations=0,actual_workflow_verified=False)))


if __name__=="__main__":main()
