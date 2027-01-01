"""Fixed extension ordinary source history and manual/stop lifecycle."""
import argparse
from collections import Counter
import copy
import hashlib
import json
from pathlib import Path
from best_practices_oracle import PI,equal
from compare import require
from original_source_internal_checks_oracle import fixtures,app_table,checked
from original_app_internal_checks_oracle import snapshot
from original_source_auto_rebase_oracle import evaluate
from original_source_closed_history_oracle import source_reference,SOURCE_FILES
from original_all_app_closed_history_source_oracle import canonical
from original_all_app_manual_stop_source_oracle import comparison,labels
from original_all_app_manual_stop_native_oracle import source_snapshot,compare
from original_combined_ordinary_lifecycle_oracle import derive,DATA,DATA_SHA,FLAGS

ROOT=Path(__file__).resolve().parents[1]
HISTORY_SHA="716461cd2558a6c37314006cb45cfda03ef1f554e69df2530e3f01e96bf84af2"
LABEL_SHA="a1ce9587b70b9a4864987e73b83f81d13a2f9b6d4e2496d48f1838a79e444828"
HISTORY_DATA=ROOT/"src/reconcile/lifecycle/source_extension_history_data.json"
LABEL_DATA=ROOT/"src/reconcile/lifecycle/source_extension_manual_stop_data.json"
HISTORY_DATA_SHA="78b58946505fe2e8cd7a772226336630a37cce7e078f0a8b8eb325c70ed92e59"
LABEL_DATA_SHA="be583fa65b8f1ed1d51ced8664f572305db5dc6333d995a97b8e06121292c35e"


def opt(req):
    req["source_internal_checks"].update({"include_original_"+flag:True for flag in FLAGS})
    return req


def tables(original,source,app):
    cases=derive(original,source,app);raw=DATA.read_bytes()
    equal(hashlib.sha256(raw).hexdigest(),DATA_SHA);equal(cases,json.loads(raw))
    history=checked(ROOT/"fixtures/original-complete-tree-source/branch-history-all-app.reference.json",HISTORY_SHA)
    label_source=checked(ROOT/"fixtures/original-complete-tree-source/manual-stop-all-app.reference.json",LABEL_SHA)
    entries=[];manual=[];closed_cases=[];manual_cases=[]
    for c in cases:
        scope,=[s for s in app["scopes"]if s["project"]==c["project"]]
        h,=[p for p in history["projects"][c["project"]]["cases"]if p["scenario"]==c["scenario"]]
        l,=[p for p in label_source["projects"][c["project"]]["cases"]if p["scenario"]==c["scenario"]]
        sealed=dict(h);presentation=sealed.pop("presentation_sha256")
        equal(hashlib.sha256(canonical(sealed)).hexdigest(),presentation)
        equal((h["observation_sha256"],l["source_observation_sha256"],l["source_presentation_sha256"]),(c["source_observation_sha256"],c["source_observation_sha256"],presentation))
        for r in c["roster"]:
            if r["lane"]=="app":continue
            row,=[r2 for r2 in h["rows"]if r2["source_branch"]==r["name"]]
            lab,=[l2 for l2 in l["rows"]if l2["source_branch"]==r["name"]]
            require(r["name"]not in h["represented"]and r["name"]not in l["represented"])
            equal(len(row["members"]),len(r["group"]["updates"]));equal(len(lab["members"]),len(row["members"]))
            labels(lab)
            for m in lab["members"]:labels(m)
            old=None
            if row["branch_prefix_old"]!=row["branch_prefix"]:
                require(isinstance(row["branch_prefix_old"],str))
                old=row["source_branch"].replace(row["branch_prefix"],row["branch_prefix_old"],1)
            entry=dict(source_observation_sha256=c["source_observation_sha256"],source_presentation_sha256=presentation,local_base=scope["local_base"],
                group=r["group"],branch=row["source_branch"],target_branch=row["base_branch"],pr_title=row["pr_title"],old_branch=old,recreate_closed=row["recreate_closed"])
            entries.append(entry);manual.append(dict(source_observation_sha256=c["source_observation_sha256"],source_presentation_sha256=presentation,
                group=r["name"],rebase_label=lab["rebase_label"],stop_updating_label=lab["stop_updating_label"]))
            for matched in (False,True):
                number=17;allow=row["recreate_closed"]
                hs=[dict(number=number,branch=row["source_branch"],pr_title=row["pr_title"],target_branch=row["base_branch"],readback="closed")]if matched else []
                lookups=0 if allow else 1 if matched or row["branch_prefix"]==row["branch_prefix_old"]else 2
                closed_cases.append(dict(name=c["project"]+":"+c["scenario"]+":"+row["source_branch"]+":"+str(matched),
                    presentation=row,history=hs,source_found=number if matched and not allow else None,lookup_calls=lookups,readback_calls=int(matched and not allow)))
            for name,title,ls,checkbox,requested,stopped in (
                ("title","rebase! "+row["pr_title"],[],False,True,False),("label",row["pr_title"],[lab["rebase_label"]],False,True,False),
                ("checkbox",row["pr_title"],[],True,True,None),("none",row["pr_title"],[],False,False,False),
                ("stop",row["pr_title"],[lab["stop_updating_label"]],False,False,True),("manual_stop",row["pr_title"],[lab["rebase_label"],lab["stop_updating_label"]],False,True,True)):
                manual_cases.append(dict(name=c["project"]+":"+c["scenario"]+":"+row["source_branch"]+":"+name,source_branch=row["source_branch"],
                    target_branch=row["base_branch"],title=title,rebase_label=lab["rebase_label"],stop_updating_label=lab["stop_updating_label"],
                    labels=ls,checkbox=checkbox,requested=requested,stopped=stopped))
    equal((len(entries),len(manual),len(closed_cases),len(manual_cases)),(31,31,62,186))
    return cases,history,label_source,dict(schema=1,entries=entries),manual,closed_cases,manual_cases


def checked_tables(original,source,app):
    result=tables(original,source,app)
    for p,d,v in ((HISTORY_DATA,HISTORY_DATA_SHA,result[3]),(LABEL_DATA,LABEL_DATA_SHA,result[4])):
        raw=p.read_bytes();equal(hashlib.sha256(raw).hexdigest(),d);equal(v,json.loads(raw))
    return result


def native(binary,original,app,result):
    cases,history,label_source,table,_,_,_=result;counts=Counter()
    for c in cases:
        known=[r for r in c["roster"]if r["lane"]!="app"]
        if not known:continue
        scope,=[s for s in app["scopes"]if s["project"]==c["project"]]
        point,=[p for p in scope["scenarios"]if p["scenario"]==c["scenario"]]
        h,=[p for p in history["projects"][c["project"]]["cases"]if p["scenario"]==c["scenario"]]
        l,=[p for p in label_source["projects"][c["project"]]["cases"]if p["scenario"]==c["scenario"]]
        entries={e["branch"]:e for e in table["entries"]if e["source_observation_sha256"]==c["source_observation_sha256"]}
        groups=[dict(group=r["group"],pending=r["pending"])for r in known]
        by_name={r["name"]:r for r in known}
        closed=[dict(number=10+i,branch=e["branch"],pr_title=e["pr_title"],target_branch=e["target_branch"],
            state="closed",readback="closed",readback_number=10+i)for i,e in enumerate(entries.values())]
        by_closed={r["branch"]:r["number"]for r in closed}
        base=scope["local_base"];target=next(iter(entries.values()))["target_branch"]
        for matched in (False,True):
            req=opt(snapshot(original,scope,point,groups));req.pop("pr_creation_order")
            req["source_closed_history"]=dict(base=base,target_branch=target,source_observation_sha256=point["observation_sha256"],
                source_presentation_sha256=h["presentation_sha256"],complete=True,closed=closed if matched else [])
            got=evaluate(binary,req);ready=[n for n in c["known_order"]if n in entries and not by_name[n]["pending"]and(not matched or entries[n]["recreate_closed"])]
            admitted=set(ready[:2]if c["project"]==PI else ready)
            for item in got["decisions"]:
                name=item["group"];e=entries[name];allow=e["recreate_closed"];held=matched and not allow
                status="source_recreation_allowed"if allow else "matching_closed_pr"if held else "no_matching_closed_pr"
                equal(item["source_closed_history"],dict(status=status,source_observation_sha256=e["source_observation_sha256"],source_presentation_sha256=e["source_presentation_sha256"],
                    source_branch=name,target_branch=e["target_branch"],pr_title=e["pr_title"],recreate_closed=allow,matched_closed_number=by_closed[name]if held else None))
                action="hold_closed"if held else "hold_checks"if by_name[name]["pending"]else "create"if name in admitted else "hold_quota"
                equal(item["action"],action);counts["closed_"+action]+=1
            equal(got["dashboard_update"],None);counts["closed_snapshots"]+=1
        for variant in ("manual","none","stop_none","stop"):
            req,expected=source_snapshot(original,scope,point,h,l,variant,groups)
            opt(req)
            for key,value in compare(binary,req,expected).items():counts[key]+=value
            counts["manual_snapshots"]+=1
        if c["scenario"]=="mixed_age":
            prior,=[p for p in cases if p["project"]==c["project"] and p["scenario"]=="all_ready"]
            current={r["name"]:r for r in known}
            stale=[dict(group=r["group"],pending=r["pending"])for r in prior["roster"]
                if r["name"]in current and r["group"]!=current[r["name"]]["group"]]
            if stale:
                req=opt(snapshot(original,scope,point,stale))
                req["source_closed_history"]=dict(base=base,target_branch=target,source_observation_sha256=point["observation_sha256"],
                    source_presentation_sha256=h["presentation_sha256"],complete=True,closed=[])
                for item in evaluate(binary,req)["decisions"]:
                    equal(item["action"],"hold_incomplete")
                    equal(item["source_closed_history"]["status"],"presentation_unavailable")
                    counts["stale_closed_held"]+=1
                req,expected=source_snapshot(original,scope,point,h,l,"stale",stale)
                opt(req)
                for key,value in compare(binary,req,expected).items():counts[key]+=value
    return dict(counts)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--source-reference",action="store_true");p.add_argument("--binary",type=Path);a=p.parse_args()
    original,_,source=fixtures(a.reference_root);app=app_table();result=checked_tables(original,source,app)
    closed_count=manual_count=None
    if a.source_reference:
        for name,d in SOURCE_FILES.items():equal(hashlib.sha256((a.reference_root/name).read_bytes()).hexdigest(),d)
        # Independent source comparator reads stdin; keep bounded packets.
        closed_count=sum(source_reference(a.reference_root,result[5][i:i+10])for i in range(0,len(result[5]),10))
        manual_count=comparison(a.reference_root,result[6])
    print(json.dumps(dict(extension_groups=len(result[3]["entries"]),recreation_allowed=sum(e["recreate_closed"]for e in result[3]["entries"]),
        source_closed_cases=closed_count,source_manual_stop_cases=manual_count,native=native(a.binary,original,app,result)if a.binary else None,external_operations=0)))
if __name__=="__main__":main()
