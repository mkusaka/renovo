"""Fixed original Pi regex package-version singleton ordinary lifecycle comparison."""
import argparse
import hashlib
import json
from pathlib import Path
from best_practices_oracle import PI,equal
from compare import require
from original_source_internal_checks_oracle import fixtures, app_table, actual_source, checked
from original_app_internal_checks_oracle import snapshot, expected_review
from original_source_auto_rebase_oracle import evaluate
from original_pure_actions_lifecycle_oracle import CAP_SHA,LITERAL_SHA

ROOT=Path(__file__).resolve().parents[1]
DATA_SHA="6113fad2bb853ea2425894b9d61ff747bf6a24ea74fc853de3e564d819c3e080"


def points(source,app):
    scope,=[s for s in app["scopes"]if s["project"]==PI]
    cap=checked(ROOT/"fixtures/original-complete-tree-source/branch-capacity.reference.json",CAP_SHA)["projects"][PI]
    literal=checked(ROOT/"fixtures/original-complete-tree-source/literal-artifacts.reference.json.gz",LITERAL_SHA,True)["results"][PI]
    rows=[]
    for p in source["results"][PI]["branch_witness"]:
        q,=[q for q in scope["scenarios"]if q["scenario"]==p["scenario"]]
        lr,=[q2 for q2 in literal["branch_witness"]if q2["scenario"]==p["scenario"]]
        cr,=[q2 for q2 in cap["cases"]if q2["scenario"]==p["scenario"]]
        for b in p["branches"]:
            if len(b["members"])!=1 or b["members"][0]["manager"]!="regex" or b["members"][0]["type"]=="replacement":continue
            m=b["members"][0];u,=[u for u in q["unrepresented"]if u["source_branch"]==b["name"]]
            equal((u["reason"],u["member_count"],u["source_pending"]),("non_npm_worker",1,b["pending"]))
            equal((m["manager"],m["datasource"],m["dep_type"],m["name"],m["file"],m["current_digest"],m["digest"]),("regex","github-releases",None,"jdx/jactionlint",".github/workflows/workflow-lint.yml",None,None))
            f,=[f for f in p["flattened"]if f["source_branch_name"]==b["name"] and all(f[k]==v for k,v in m.items())]
            equal((f["source_automerge"],f["source_platform_automerge"],f["source_automerge_type"]),(True,False,"pr"))
            lb,=[b2 for b2 in lr["source_literal_artifact_witness"]if b2["branch"]==b["name"]]
            st,=lb["steps"];require(lb["source_literal_sequence_complete"] and not lb["executable"])
            equal((st["dep_index"],st["new_value"],st["status"]),(0,m["value"],"changed"))
            old=m["replace_string"];equal(old.count(m["current_value"]),1)
            new=old.replace(m["current_value"],m["value"])
            changed,=[f for f in lb["changed_files"]if f["path"]==m["file"]]
            equal(changed["contents"].count(new),1)
            o,=[o for o in p["observed"]if o["manager"]=="regex" and o["file"]==m["file"] and o["name"]==m["name"] and o["ordinal"]==st["dep_index"]]
            require(any((r["type"],r["value"],r["pending"])==(m["type"],m["value"],m["pending"])for r in o["updates"]))
            cl,=[r for r in cr["rows"]if r["source_branch"]==b["name"]];equal(cl["ordinary_branch_limit"],10)
            rows.append(dict(source_observation_sha256=q["observation_sha256"],name=b["name"],ordinal=st["dep_index"],current=m["current_value"],
                current_version=m["current_version"],release=m["release"],target=m["value"],kind=m["type"],pending=m["pending"],pending_versions=m["pending_versions"],
                branch_limit=cl["ordinary_branch_limit"],source_group_name=f["source_group_name"],source_group_slug=f["source_group_slug"],old_literal=old,new_literal=new))
    equal((len(rows),sum(r["pending"]for r in rows)),(4,1))
    raw=(ROOT/"src/planner/operations/composite/original_regex_ordinary_data.json").read_bytes()
    equal(hashlib.sha256(raw).hexdigest(),DATA_SHA);equal(rows,json.loads(raw))
    return scope,rows


def group(row):
    return dict(name=row["name"],updates=[dict(dep=dict(current=row["old_literal"],datasource="github-releases",file=".github/workflows/workflow-lint.yml",manager="regex",name="jdx/jactionlint"),
        next=row["new_literal"])])


def native(binary,original,scope,rows):
    count=0
    for point in scope["scenarios"]:
        selected=[r for r in rows if r["source_observation_sha256"]==point["observation_sha256"]]
        if not selected:continue
        req=snapshot(original,scope,point,[{"group":group(r)}for r in selected])
        old=evaluate(binary,req);require(all(i["action"]=="hold_checks"for i in old["decisions"]))
        req["source_internal_checks"]["include_original_regex_ordinary"]=True;req["source_group_merge_intents"]=True
        got=evaluate(binary,req);s=got["source_internal_checks_summary"]
        equal(s["source_regex_ordinary"],dict(represented_groups=len(selected),represented_members=len(selected),local_artifact_equivalent=False,
            actual_tool_verified=False))
        equal(s["represented_app_groups"],len(point["groups"]));equal(len(s["unrepresented_source_branches"]),len(point["unrepresented"])-len(selected))
        for r in selected:
            item,=[i for i in got["decisions"]if i["group"]==r["name"]]
            equal(item["action"],"hold_checks" if r["pending"] else "create")
            equal(item["source_internal_checks"],expected_review(point,r["pending"]))
            equal(item["merge_intent"],dict(status="disabled_by_trusted_policy",mode="renovo_managed_pr"))
            count+=1
        equal(got["dashboard_update"],None)
    return count


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--source-reference",action="store_true");p.add_argument("--binary",type=Path);a=p.parse_args()
    original,_,source=fixtures(a.reference_root);scope,rows=points(source,app_table())
    print(json.dumps(dict(fixed_groups=len(rows),pending=sum(r["pending"]for r in rows),
        source_cases=actual_source(a.reference_root,[dict(name=r["source_observation_sha256"]+":"+r["name"],pending=r["pending"])for r in rows])if a.source_reference else None,
        native_groups=native(a.binary,original,scope,rows)if a.binary else None,external_operations=0,artifact_equivalent=False,actual_tool_verified=False)))


if __name__=="__main__":main()
