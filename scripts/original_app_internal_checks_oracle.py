"""Complete fixed ordinary npm app Group lifecycle source comparison."""
import argparse
import copy
import json
from pathlib import Path
from best_practices_oracle import equal
from compare import require
from original_source_auto_rebase_oracle import evaluate,HEADS
from original_source_internal_checks_oracle import fixtures,app_table,candidate,summary,actual_source

ROOT=Path(__file__).resolve().parents[1]


def snapshot(original,scope,point,groups,open_groups=None):
    p=original["projects"][scope["project"]];receipt=p["expected_pin_receipt"]
    base=scope["local_base"]
    desired=[copy.deepcopy(g["group"])for g in groups]
    return dict(base=base,complete=True,desired=desired,open=open_groups or [],created_last_hour=0,
        pr_creation_order=[g["name"]for g in desired],
        policy=dict(dependencyDashboard=True,automerge=False,prConcurrentLimit=0,prHourlyLimit=0),
        repository_lifecycle_policy=dict(base=base,config=p["profile"]["config"],config_sha256=receipt["config_sha256"]),
        source_internal_checks=dict(candidate_request=candidate(original,scope["project"],point["scenario"],scope["source_base"]),
            expected_observation_sha256=point["observation_sha256"],complete=True,ordinary_unpend_request_absent=True))


def expected_review(point,pending):
    return dict(status="pending" if pending is True else "ready" if pending is False else "unrepresented",
        source_observation_sha256=point["observation_sha256"],source_pending=pending,executable=False)


def run(binary,req,scope,point):
    report=evaluate(binary,req)
    equal(report.pop("source_internal_checks_summary"),summary(scope,point["scenario"]))
    equal(report["dashboard_update"],None)
    return report


def legacy_ready(binary,req,ready):
    old=copy.deepcopy(req);old.pop("source_internal_checks")
    names={g["group"]["name"]for g in ready}
    old["desired"]=[g for g in old["desired"]if g["name"]in names]
    old["pr_creation_order"]=[g for g in old["pr_creation_order"]if g in names]
    return {item["group"]:item for item in evaluate(binary,old)["decisions"]}


def native(binary,original,app):
    counts=dict(create_snapshots=0,ready_groups=0,pending_groups=0,source_branch_records=0,
        represented_app_members=0,held_unrepresented_records=0,membership_updates=0,stale_previous_groups_held=0)
    for scope in app["scopes"]:
        for point in scope["scenarios"]:
            groups=point["groups"]
            req=snapshot(original,scope,point,groups)
            got=run(binary,req,scope,point)
            expected={g["group"]["name"]:g for g in groups}
            previous=legacy_ready(binary,req,[g for g in groups if not g["pending"]])
            equal(len(got["decisions"]),len(groups))
            for item in got["decisions"]:
                value=expected[item["group"]];pending=value["pending"]
                equal(item.pop("source_internal_checks"),expected_review(point,pending))
                if pending:
                    equal(item["action"],"hold_checks");counts["pending_groups"]+=1
                else:
                    equal(item,previous[item["group"]]);counts["ready_groups"]+=1
            counts["create_snapshots"]+=1
            counts["source_branch_records"]+=point["source_branch_count"]
            counts["represented_app_members"]+=sum(len(g["members"])for g in groups)
            counts["held_unrepresented_records"]+=len(point["unrepresented"])
        point,=[p for p in scope["scenarios"]if p["scenario"]=="mixed_age"]
        transitions=[t for t in app["membership_transitions"]if t["project"]==scope["project"]]
        current=[dict(group=t["current"])for t in transitions]
        old=[dict(number=20+i,group=t["previous"],head=HEADS[scope["project"]],bot_owned=True,manually_edited=False)
             for i,t in enumerate(transitions)]
        req=snapshot(original,scope,point,current,old)
        got=run(binary,req,scope,point)
        previous=legacy_ready(binary,req,current)
        for item in got["decisions"]:
            equal(item.pop("source_internal_checks"),expected_review(point,False))
            equal(item["action"],"update");equal(item,previous[item["group"]]);counts["membership_updates"]+=1
        # A previous all-ready Group is an actual source Group, but not the
        # current mixed-age identity. No stale edit may be considered ready.
        stale=[dict(group=t["previous"])for t in transitions]
        req=snapshot(original,scope,point,stale)
        got=run(binary,req,scope,point)
        for item in got["decisions"]:
            equal(item.pop("source_internal_checks"),expected_review(point,None))
            equal(item["action"],"hold_checks");counts["stale_previous_groups_held"]+=1
    return counts


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--source-reference",action="store_true")
    p.add_argument("--binary",type=Path)
    a=p.parse_args()
    original,_,_=fixtures(a.reference_root);app=app_table()
    points=[dict(name=s["project"]+":"+p["scenario"]+":"+g["group"]["name"],pending=g["pending"])
        for s in app["scopes"]for p in s["scenarios"]for g in p["groups"]]
    equal(len(points),38)
    print(json.dumps(dict(expected_source_groups=len(points),source_reference_cases=actual_source(a.reference_root,points)if a.source_reference else 0,
        native=native(a.binary.resolve(),original,app)if a.binary else None,
        source_only=not a.source_reference and a.binary is None,external_operations=0),indent=2))


if __name__=="__main__":
    main()
