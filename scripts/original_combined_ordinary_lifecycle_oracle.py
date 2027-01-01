"""Aggregate all fixed ordinary source lanes into one typed reconciliation."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
from best_practices_oracle import PI,equal
from compare import require
from original_source_internal_checks_oracle import fixtures,app_table,actual_source,checked
from original_app_internal_checks_oracle import snapshot,expected_review
from original_source_auto_rebase_oracle import evaluate
import original_singleton_nodenv_oracle as node
import original_pure_actions_lifecycle_oracle as actions
import original_mixed_pin_lifecycle_oracle as mixed_pin
import original_package_manager_lifecycle_oracle as pm
import original_regex_ordinary_lifecycle_oracle as regex
import original_mixed_app_node_lifecycle_oracle as app_node
import original_remaining_ordinary_lifecycle_oracle as remaining

ROOT=Path(__file__).resolve().parents[1]
DATA=ROOT/"tests/support/original_combined_ordinary_cases.json"
DATA_SHA="69d444e367e41821d543ac0ea1922b44dde33fd393886260b50c484f643c61a0"
PRIORITY_SHA="63448f75c7b5b2dbbd6a7fe6f4d573fd024c570682addd1a44c62355cafea8fd"
FLAGS=("singleton_nodenv","pure_actions","mixed_pin","package_manager","regex_ordinary","mixed_app_node","remaining_ordinary")


def derive(original,source,app):
    priority=checked(ROOT/"fixtures/original-complete-tree-source/branch-priority.reference.json",PRIORITY_SHA)["projects"]
    capacity=checked(ROOT/"fixtures/original-complete-tree-source/branch-capacity.reference.json",actions.CAP_SHA)
    ext={}
    def add(lane,rows,group):
        for r in rows:
            key=(r["source_observation_sha256"],r["name"]);require(key not in ext)
            ext[key]=(lane,group(r))
    add("singleton_nodenv",node.points(source,app)[1],node.group)
    add("pure_actions",actions.checked_points(source,app),actions.group)
    add("mixed_pin",mixed_pin.points(source,app)[1],mixed_pin.group)
    add("package_manager",pm.points(original,source,app)[1],pm.group)
    add("regex_ordinary",regex.points(source,app)[1],regex.group)
    add("mixed_app_node",app_node.points(source,app)[1],app_node.group)
    add("remaining_ordinary",remaining.checked_points(source,app)[1],remaining.group)
    cases=[];totals=Counter();held=Counter()
    for scope in app["scopes"]:
        project=scope["project"]
        for point in scope["scenarios"]:
            scenario=point["scenario"];seal=point["observation_sha256"]
            src,=[p for p in source["results"][project]["branch_witness"]if p["scenario"]==scenario]
            p,=[p for p in priority[project]["cases"]if p["scenario"]==scenario];equal(p["observation_sha256"],seal)
            cap,=[c for c in capacity["projects"][project]["cases"]if c["scenario"]==scenario]
            equal(cap["source_observation_sha256"],seal)
            known={r["group"]["name"]:("app",r["group"])for r in point["groups"]}
            known.update({name:v for (sha,name),v in ext.items()if sha==seal})
            roster=[];unknown=[]
            for b,c in zip(src["branches"],cap["rows"],strict=True):
                name=b["name"];equal(name,c["source_branch"])
                members=len(b["members"]);equal(c["ordinary_branch_limit"],10 if project==PI else 0)
                equal(c["ordinary_pr_hourly_limit"],2 if project==PI else 0)
                equal(c["ordinary_pr_concurrent_limit"],10 if project==PI else 0)
                if name in known:
                    lane,g=known[name];equal(len(g["updates"]),members)
                    equal(b["mode"],"pr")
                    roster.append(dict(name=name,lane=lane,group=g,pending=b["pending"],automerge=b["auto"],platform=b["platform"],
                        branch_limit=c["ordinary_branch_limit"]))
                    totals.update({"branches":1,"members":members,"pending":int(b["pending"])})
                else:
                    h,=[u for u in point["unrepresented"]if u["source_branch"]==name]
                    equal((h["source_pending"],h["member_count"]),(b["pending"],members))
                    unknown.append(h);held.update({"branches":1,"members":members,h["reason"]:1})
            equal([b["name"]for b in src["branches"]],point["source_roster_order"])
            equal(len(roster)+len(unknown),point["source_branch_count"])
            known_order=[name for name in p["order"]if name in known]
            equal(len(known_order),len(roster))
            # Existing independent observed source existence conditions. Unknown
            # rows may count if actually observed existing, never created.
            ledgers=[]
            for c in capacity["ordinary_source_conditions"]:
                prefix=project+":"+scenario+":"
                if not c["name"].startswith(prefix):continue
                name=c["name"][len(prefix):]
                if name not in ("none","all","before_limit_10","at_limit_10"):continue
                equal(c["observed"],point["source_roster_order"])
                existing=[d["source_branch"]for d in c["decisions"]if d["existing"]]
                equal(len(existing),c["count"])
                expected={d["source_branch"]:d for d in c["decisions"]}
                available=2 if project==PI else len(roster);reserved=0;results=[]
                for key in known_order:
                    r,=[r for r in roster if r["name"]==key]
                    d=expected[key];limit=r["branch_limit"];exists=key in existing
                    equal(d["hold"],not exists and limit>0 and len(existing)>=limit)
                    status="existing_branch"if exists else "branch_limit_reached"if limit>0 and len(existing)+reserved>=limit else "opening_fits"
                    action="hold_checks"if r["pending"]else "hold_quota"if status=="branch_limit_reached"or not available else "create"
                    take=action=="create"and not exists
                    results.append(dict(name=key,action=action,status=status,exists=exists,reserved_before=reserved,new_branch_reserved=take))
                    if action=="create":available-=1
                    if take:reserved+=1
                ledgers.append(dict(name=name,existing=existing,reserved=reserved,results=results))
            require(ledgers and {c["name"]for c in ledgers}>={"none","all"})
            cases.append(dict(project=project,scenario=scenario,source_observation_sha256=seal,source_roster_order=point["source_roster_order"],
                source_pending_count=point["source_pending_count"],app_groups=len(point["groups"]),app_members=sum(len(r["members"])for r in point["groups"]),
                known_order=known_order,roster=roster,unsupported=unknown,ledgers=ledgers))
    equal(dict(totals),dict(branches=69,members=155,pending=totals["pending"]))
    equal(dict(held),dict(branches=10,members=13,maintenance_worker=6,non_npm_worker=1,replacement_worker=3))
    equal(len(cases),6)
    return cases


def native(binary,original,app,cases):
    counts=Counter()
    for c in cases:
        scope,=[s for s in app["scopes"]if s["project"]==c["project"]]
        point,=[p for p in scope["scenarios"]if p["scenario"]==c["scenario"]]
        by_name={r["name"]:r for r in c["roster"]}
        for l in c["ledgers"]:
            req=snapshot(original,scope,point,[{"group":r["group"]}for r in c["roster"]])
            req.pop("pr_creation_order")
            req["source_internal_checks"].update({"include_original_"+flag:True for flag in FLAGS})
            req["source_group_merge_intents"]=True
            req["source_branch_capacity"]=dict(base=scope["local_base"],source_observation_sha256=point["observation_sha256"],complete=True,
                ordinary_dashboard_request_absent=True,branches=[dict(source_branch=n,exists=n in l["existing"])for n in c["source_roster_order"]])
            got=evaluate(binary,req)
            if l["name"]=="none":
                explicit=dict(req,pr_creation_order=c["known_order"]);equal(evaluate(binary,explicit),got)
            s=got["source_internal_checks_summary"]
            equal((s["source_roster_order"],s["source_pending_count"],s["represented_app_groups"],s["represented_app_members"]),
                  (c["source_roster_order"],c["source_pending_count"],c["app_groups"],c["app_members"]))
            equal(s["unrepresented_source_branches"],c["unsupported"])
            equal(s["unrepresented_pending_branches"],[u["source_branch"]for u in c["unsupported"]if u["source_pending"]])
            for lane,field in (("singleton_nodenv","source_nodenv"),("pure_actions","source_pure_actions"),("mixed_pin","source_mixed_pin"),
                    ("package_manager","source_package_manager"),("regex_ordinary","source_regex_ordinary"),("mixed_app_node","source_mixed_app_node"),("remaining_ordinary","source_remaining_ordinary")):
                rs=[r for r in c["roster"]if r["lane"]==lane]
                q=s[field];equal(q["represented_groups"],len(rs));equal(q.get("represented_occurrences",q.get("represented_members")),sum(len(r["group"]["updates"])for r in rs))
                require(not q["local_artifact_equivalent"])
            cap=got["source_branch_capacity_summary"];equal(cap["observed_existing_branches"],len(l["existing"]));equal(cap["reserved_new_branch_intents"],l["reserved"])
            equal(len(got["decisions"]),len(c["roster"]))
            for e in l["results"]:
                r=by_name[e["name"]];item,=[i for i in got["decisions"]if i["group"]==e["name"]]
                equal(item["action"],e["action"]);equal(item["source_internal_checks"],expected_review(point,r["pending"]))
                equal(item["merge_intent"],dict(status="disabled_by_trusted_policy",mode="renovo_managed_pr")if r["automerge"]else dict(status="member_opt_out",mode=None))
                b=item["source_branch_capacity"]
                equal((b["status"],b["source_branch_exists"],b["source_branch_limit"],b["reserved_before"],b["new_branch_reserved"]),
                    (e["status"],e["exists"],r["branch_limit"],e["reserved_before"],e["new_branch_reserved"]))
                counts.update({e["action"]:1,"native_rows":1})
            equal(got["dashboard_update"],None);counts["native_snapshots"]+=1
    return dict(counts)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--source-reference",action="store_true");p.add_argument("--binary",type=Path);a=p.parse_args()
    original,_,source=fixtures(a.reference_root);app=app_table();cases=derive(original,source,app)
    raw=DATA.read_bytes();equal(hashlib.sha256(raw).hexdigest(),DATA_SHA);equal(cases,json.loads(raw))
    points=[dict(name=c["source_observation_sha256"]+":"+r["name"],pending=r["pending"])for c in cases for r in c["roster"]]
    print(json.dumps(dict(known_groups=len(points),members=sum(len(r["group"]["updates"])for c in cases for r in c["roster"]),
        unsupported_groups=sum(len(c["unsupported"])for c in cases),unsupported_members=sum(u["member_count"]for c in cases for u in c["unsupported"]),
        pending=sum(p["pending"]for p in points),source_cases=actual_source(a.reference_root,points)if a.source_reference else None,
        native=native(a.binary,original,app,cases)if a.binary else None,external_operations=0,whole_artifact_verified=False)))
if __name__=="__main__":main()
