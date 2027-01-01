"""Fixed original mixed npm/nodenv ordinary source membership transition."""
import argparse,hashlib,json
from pathlib import Path
from best_practices_oracle import ESLINT,equal
from compare import require
from original_source_internal_checks_oracle import fixtures,app_table,actual_source,checked
from original_app_internal_checks_oracle import snapshot,expected_review
from original_source_auto_rebase_oracle import evaluate,HEADS
from original_pure_actions_lifecycle_oracle import CAP_SHA,LITERAL_SHA
ROOT=Path(__file__).resolve().parents[1]
DATA_SHA="d816b77cbb4ab3864d754d32ec9327b7b840d9346ee2cdeeb4fa2eb5f969b130"


def points(source,app):
    scope,=[s for s in app["scopes"]if s["project"]==ESLINT]
    cap=checked(ROOT/"fixtures/original-complete-tree-source/branch-capacity.reference.json",CAP_SHA)["projects"][ESLINT]
    literal=checked(ROOT/"fixtures/original-complete-tree-source/literal-artifacts.reference.json.gz",LITERAL_SHA,True)["results"][ESLINT]
    rows=[]
    for p in source["results"][ESLINT]["branch_witness"]:
        q,=[q for q in scope["scenarios"]if q["scenario"]==p["scenario"]]
        lr,=[q2 for q2 in literal["branch_witness"]if q2["scenario"]==p["scenario"]]
        cr,=[q2 for q2 in cap["cases"]if q2["scenario"]==p["scenario"]]
        bs=[b for b in p["branches"]if b["name"]=="renovate/all-minor-patch"]
        if not bs:continue
        b,=bs;lb,=[b2 for b2 in lr["source_literal_artifact_witness"]if b2["branch"]==b["name"]]
        u,=[u for u in q["unrepresented"]if u["source_branch"]==b["name"]]
        equal((u["reason"],u["member_count"],u["source_pending"]),("runtime_tool_graph",len(b["members"]),False))
        require(lb["source_literal_sequence_complete"]and not lb["executable"])
        members=[]
        for m,st in zip(b["members"],lb["steps"],strict=True):
            equal((m["manager"],m["file"],m["name"],m["type"],m["value"],m["digest"]),(st["manager"],st["file"],st["name"],st["type"],st["new_value"],st["new_digest"]))
            equal((st["status"],m["pending"]),("changed",False))
            o,=[o for o in p["observed"]if o["manager"]==m["manager"]and o["file"]==m["file"]and o["name"]==m["name"]and o["ordinal"]==st["dep_index"]]
            require(any((r["type"],r["value"],r["digest"],r["pending_versions"])==(m["type"],m["value"],None,m["pending_versions"])for r in o["updates"]))
            f,=[f for f in p["flattened"]if f["source_branch_name"]==b["name"]and all(f[k]==v for k,v in m.items())]
            equal((f["source_automerge"],f["source_platform_automerge"],f["source_automerge_type"]),(False,True,"pr"))
            file,=[f for f in lb["changed_files"]if f["path"]==m["file"]]
            if m["manager"]=="npm":
                require(m["dep_type"]in("dependencies","devDependencies")and m["type"]in("minor","patch"))
                equal(json.loads(file["contents"])[m["dep_type"]][m["name"]],m["value"])
            else:
                equal((m["manager"],m["datasource"],m["dep_type"],m["type"],m["name"],m["file"]),("nodenv","node-version",None,"minor","node",".node-version"))
                equal(file["contents"].strip(),m["value"])
            members.append(dict(manager=m["manager"],datasource=m["datasource"],dep_type=m["dep_type"],kind=m["type"],file=m["file"],ordinal=st["dep_index"],
                name=m["name"],current=m["current_value"],current_version=m["current_version"],release=m["release"],target=m["value"],
                pending_versions=m["pending_versions"],source_is_bump=m["source_is_bump"],source_group_name=f["source_group_name"],source_group_slug=f["source_group_slug"]))
        c,=[c for c in cr["rows"]if c["source_branch"]==b["name"]];equal(c["ordinary_branch_limit"],0)
        rows.append(dict(source_observation_sha256=q["observation_sha256"],name=b["name"],branch_limit=0,members=members))
    equal([len(r["members"])for r in rows],[5,3])
    equal([m["pending_versions"]for m in rows[1]["members"]if m["name"]=="tslib"],[["2.3.0"]])
    raw=(ROOT/"src/planner/operations/composite/original_mixed_app_node_data.json").read_bytes()
    equal(hashlib.sha256(raw).hexdigest(),DATA_SHA);equal(rows,json.loads(raw))
    return scope,rows


def group(row):
    return dict(name=row["name"],updates=[dict(dep=dict(current=m["current"],datasource=m["datasource"],file=m["file"],manager=m["manager"],name=m["name"]),next=m["target"])for m in row["members"]])


def native(binary,original,scope,rows):
    count=0
    for point in scope["scenarios"]:
        selected=[r for r in rows if r["source_observation_sha256"]==point["observation_sha256"]]
        if not selected:continue
        r,=selected;req=snapshot(original,scope,point,[{"group":group(r)}])
        old=evaluate(binary,req);equal(old["decisions"][0]["action"],"hold_checks")
        req["source_internal_checks"]["include_original_mixed_app_node"]=True;req["source_group_merge_intents"]=True
        got=evaluate(binary,req);s=got["source_internal_checks_summary"]
        equal(s["source_mixed_app_node"],dict(represented_groups=1,represented_members=len(r["members"]),local_artifact_equivalent=False,actual_runtime_verified=False))
        equal(s["represented_app_groups"],len(point["groups"]));equal(len(s["unrepresented_source_branches"]),len(point["unrepresented"])-1)
        item,=got["decisions"];equal(item["action"],"create");equal(item["source_internal_checks"],expected_review(point,False))
        equal(item["merge_intent"],dict(status="member_opt_out",mode=None));equal(got["dashboard_update"],None);count+=1
        if point["scenario"]=="mixed_age":
            req["open"]=[dict(number=7,group=group(rows[0]),head=HEADS[ESLINT],bot_owned=True,manually_edited=False)]
            item,=evaluate(binary,req)["decisions"];equal(item["action"],"update");equal(item["source_internal_checks"],expected_review(point,False));count+=1
            req["desired"]=[group(rows[0])]
            item,=evaluate(binary,req)["decisions"];equal(item["action"],"hold_checks");equal(item["source_internal_checks"],expected_review(point,None));count+=1
    return count


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--source-reference",action="store_true");p.add_argument("--binary",type=Path);a=p.parse_args()
    original,_,source=fixtures(a.reference_root);scope,rows=points(source,app_table())
    print(json.dumps(dict(fixed_groups=len(rows),members=sum(len(r["members"])for r in rows),
        source_cases=actual_source(a.reference_root,[dict(name=r["source_observation_sha256"]+":"+r["name"],pending=False)for r in rows])if a.source_reference else None,
        native_cases=native(a.binary,original,scope,rows)if a.binary else None,external_operations=0,artifact_equivalent=False)))
if __name__=="__main__":main()
