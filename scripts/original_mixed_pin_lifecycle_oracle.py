"""Fixed ESLint 9 npm pins + 1 action digest ordinary lifecycle comparison."""
import argparse
import hashlib
import json
from pathlib import Path
from best_practices_oracle import ESLINT,equal
from compare import require
from original_source_internal_checks_oracle import fixtures, app_table, actual_source, checked
from original_app_internal_checks_oracle import snapshot, expected_review
from original_source_auto_rebase_oracle import evaluate
from original_pure_actions_lifecycle_oracle import CAP_SHA,LITERAL_SHA

ROOT=Path(__file__).resolve().parents[1]
DATA_SHA="a24639c8bab966c15126ed0781c1b90fd5a8532933a26540a299a7bbb3943c57"


def points(source,app):
    scope,=[s for s in app["scopes"] if s["project"]==ESLINT]
    cap=checked(ROOT/"fixtures/original-complete-tree-source/branch-capacity.reference.json",CAP_SHA)["projects"][ESLINT]
    literal=checked(ROOT/"fixtures/original-complete-tree-source/literal-artifacts.reference.json.gz",LITERAL_SHA,True)["results"][ESLINT]
    rows=[]
    for p in source["results"][ESLINT]["branch_witness"]:
        q,=[q for q in scope["scenarios"] if q["scenario"]==p["scenario"]]
        lr,=[q2 for q2 in literal["branch_witness"] if q2["scenario"]==p["scenario"]]
        cl,=[q2 for q2 in cap["cases"] if q2["scenario"]==p["scenario"]]
        b,=[b for b in p["branches"] if b["name"]=="renovate/pin-dependencies"]
        lb,=[b2 for b2 in lr["source_literal_artifact_witness"] if b2["branch"]==b["name"]]
        u,=[u for u in q["unrepresented"] if u["source_branch"]==b["name"]]
        equal((u["reason"],u["member_count"],u["source_pending"]),("cross_lane",10,False))
        require(lb["source_literal_sequence_complete"] and not lb["executable"])
        members=[]
        for m,st in zip(b["members"],lb["steps"],strict=True):
            equal((m["manager"],m["file"],m["name"],m["type"],m["value"],m["digest"]),
                  (st["manager"],st["file"],st["name"],st["type"],st["new_value"],st["new_digest"]))
            equal((st["status"],m["pending"],m["pending_versions"]),("changed",False,[]))
            o,=[o for o in p["observed"] if o["manager"]==m["manager"] and o["file"]==m["file"] and o["name"]==m["name"] and o["ordinal"]==st["dep_index"]]
            require(any((r["type"],r["value"],r["digest"])==(m["type"],m["value"],m["digest"])for r in o["updates"]))
            f,=[f for f in p["flattened"] if f["source_branch_name"]==b["name"] and all(f[k]==v for k,v in m.items())]
            equal((f["source_automerge"],f["source_platform_automerge"],f["source_automerge_type"]),(False,True,"pr"))
            changed,=[f for f in lb["changed_files"] if f["path"]==m["file"]]
            if m["manager"]=="npm":
                equal((m["datasource"],m["dep_type"],m["type"],m["digest"]),("npm","devDependencies","pin",None))
                old=m["current_value"];new=m["value"]
                equal(json.loads(changed["contents"])["devDependencies"][m["name"]],new)
            else:
                equal((m["manager"],m["datasource"],m["dep_type"],m["type"],m["name"],m["current_value"],m["current_digest"]),
                      ("github-actions","github-tags","action","pinDigest","actions/checkout","v1",None))
                old=m["replace_string"];new=f"{m['name']}@{m['digest']} # {m['value']}"
                equal(changed["contents"].count(new),1)
            members.append(dict(manager=m["manager"],datasource=m["datasource"],dep_type=m["dep_type"],kind=m["type"],file=m["file"],ordinal=st["dep_index"],
                name=m["name"],current=m["current_value"],current_version=m["current_version"],release=m["release"],target=m["value"],digest=m["digest"],
                source_group_name=f["source_group_name"],source_group_slug=f["source_group_slug"],old_literal=old,new_literal=new))
        equal((len(members),sum(m["manager"]=="npm"for m in members)),(10,9))
        c,=[c for c in cl["rows"] if c["source_branch"]==b["name"]];equal(c["ordinary_branch_limit"],0)
        rows.append(dict(source_observation_sha256=q["observation_sha256"],name=b["name"],branch_limit=0,members=members))
    raw=(ROOT/"src/planner/operations/composite/original_mixed_pin_data.json").read_bytes()
    equal(hashlib.sha256(raw).hexdigest(),DATA_SHA);equal(rows,json.loads(raw));equal(len(rows),3)
    return scope,rows


def group(row):
    return dict(name=row["name"],updates=[dict(dep=dict(current=m["old_literal"],datasource=m["datasource"],file=m["file"],manager=m["manager"],name=m["name"]),
        next=m["new_literal"])for m in row["members"]])


def native(binary,original,scope,rows):
    count=0
    for point in scope["scenarios"]:
        r,=[r for r in rows if r["source_observation_sha256"]==point["observation_sha256"]]
        req=snapshot(original,scope,point,[{"group":group(r)}])
        old=evaluate(binary,req);equal(old["decisions"][0]["action"],"hold_checks")
        req["source_internal_checks"]["include_original_mixed_pin"]=True
        req["source_group_merge_intents"]=True
        got=evaluate(binary,req);s=got["source_internal_checks_summary"]
        equal(s["source_mixed_pin"],dict(represented_groups=1,represented_members=10,local_artifact_equivalent=False,actual_workflow_verified=False))
        equal(s["represented_app_groups"],len(point["groups"]));equal(len(s["unrepresented_source_branches"]),len(point["unrepresented"])-1)
        item,=got["decisions"];equal(item["action"],"create");equal(item["source_internal_checks"],expected_review(point,False))
        equal(item["merge_intent"],dict(status="member_opt_out",mode=None));equal(got["dashboard_update"],None)
        count+=1
    return count


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--source-reference",action="store_true");p.add_argument("--binary",type=Path);a=p.parse_args()
    original,_,source=fixtures(a.reference_root);scope,rows=points(source,app_table())
    print(json.dumps(dict(fixed_groups=len(rows),members=sum(len(r["members"])for r in rows),
        source_cases=actual_source(a.reference_root,[dict(name=r["source_observation_sha256"]+":"+r["name"],pending=False)for r in rows])if a.source_reference else None,
        native_groups=native(a.binary,original,scope,rows)if a.binary else None,external_operations=0,artifact_equivalent=False)))


if __name__=="__main__":main()
