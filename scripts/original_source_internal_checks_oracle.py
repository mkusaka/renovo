"""Ordinary source candidate age-pending groups into existing lifecycle.

Previously measured fixed source branch pending flags and exact pairs,
independent ordinary source conditional only (no source branch worker),
and independent native sealed candidate/lifecycle comparison.
"""
import argparse
import copy
import gzip
import hashlib
import json
import os
from pathlib import Path
import subprocess
from best_practices_oracle import ESLINT, PI, equal
from compare import load, require
from original_source_auto_rebase_oracle import evaluate, HEADS
from freeze_original_internal_checks import RAW_SHA,SOURCE_SHA,group,observation_seal

ROOT=Path(__file__).resolve().parents[1]
TABLE_SHA="b2785bb4dc65a3aee8668e0395d0a213fcb747fb1fdf43a888c29aca042d1131"
APP_TABLE_SHA="9c7a7df5579170893edb0f3fec5550d4b221025284e8cdb6105e48c15a4745e2"
BRANCH_SOURCE="lib/workers/repository/update/branch/index.ts"
BRANCH_SHA="c0fd84f7cadd62b7f707a6079bb25bb4fa4b375d51b7172de9df03efefc9b986"


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def checked(path,digest,compressed=False):
    raw=path.read_bytes()
    if compressed:raw=gzip.decompress(raw)
    equal(sha(raw),digest);return load(raw)


def fixtures(reference):
    equal(sha((reference/BRANCH_SOURCE).read_bytes()),BRANCH_SHA)
    original=checked(ROOT/"tests/support/original_complete_tree_cases.json",RAW_SHA)
    table=checked(ROOT/"src/planner/operations/composite/original_internal_checks_data.json",TABLE_SHA)
    source=checked(ROOT/"fixtures/original-complete-tree-source/branch-witness.reference.json.gz",SOURCE_SHA,True)
    return original,table,source


def candidate(fixture,project,scenario,base):
    raw=fixture["projects"][project]
    profile=copy.deepcopy(raw["profile"])
    profile["recommended_groups"]=fixture["recommended_groups"]
    profile["basis"]["base"]=base
    workflow=copy.deepcopy(raw["workflow"])
    if workflow is not None:workflow["basis"]["base"]=base
    case,=[c for c in raw["cases"]if c["name"]==scenario]
    observed=copy.deepcopy(case["observed"]);observed["basis"]["base"]=base
    trusted=copy.deepcopy(raw["trusted"]);trusted["policy"]["basis"]["base"]=base
    equal(observation_seal(observed,base),observation_seal(case["observed"],base))
    return dict(schema=1,extraction=dict(schema=1,profile=profile,workflow=workflow,project=project,
          tree_fixture=fixture["tree_fixture"]),observed=observed,trusted=trusted)


def source_points(table,source):
    result=[]
    for scope in table["scopes"]:
        project=scope["project"];reports={r["scenario"]:r for r in source["results"][project]["branch_witness"]}
        for scenario in ("all_ready","mixed_age"):
            for pair in scope["pairs"]:
                b,=[b for b in reports[scenario]["branches"]if b["name"]==pair["group"]["name"]]
                equal(group(b),pair["group"])
                equal(b["pending"],scenario=="mixed_age")
                result.append(dict(name=project+":"+scenario+":"+b["name"],pending=b["pending"]))
    return result


def controls(table,source):
    out=[]
    for scope in table["scopes"]:
        project=scope["project"];reports={r["scenario"]:r for r in source["results"][project]["branch_witness"]}
        first=scope["pairs"][0]["group"]
        member,=[b for b in reports["all_ready"]["branches"]if b["name"]==first["name"]][0]["members"]
        prior_current=member["current_version"]
        require(prior_current and prior_current!=first["updates"][0]["dep"]["current"])
        # A real ordinary app source group outside these seven pairs stays
        # explicitly unrepresented. It is not a fabricated new target row.
        excluded=next(b for b in reports["mixed_age"]["branches"]
            if b["name"]not in {p["group"]["name"]for p in scope["pairs"]}
            and len(b["members"])==1 and b["members"][0]["manager"]=="npm"
            and b["members"][0]["dep_type"]in("dependencies","devDependencies")
            and b["members"][0]["type"]in("major","minor","patch")
            and b["members"][0]["digest"] is None)
        out.append(dict(project=project,existing_prior_current=prior_current,
                        unrepresented_group=group(excluded),head=HEADS[project]))
    return out


PROBE=r"""
import {readFileSync} from 'node:fs';
import {stripTypeScriptTypes} from 'node:module';
import {logger} from './lib/logger/index.ts';
const rows=JSON.parse(readFileSync(0,'utf8'));
const source=readFileSync('./lib/workers/repository/update/branch/index.ts','utf8');
const a=source.indexOf('    if (!branchExists && branchConfig.pendingChecks && !unpendRequested) {');
const b=source.indexOf('    if (!branchExists) {',a+1);
if(a<0||b<=a)throw Error('fixed ordinary source creation conditional');
const fragment=source.slice(a,b);
const existingMarker='      if (!unpendRequested && config.pendingChecks) {';
if(source.split(existingMarker).length!==2)throw Error('fixed ordinary source existing conditional');
const condition=existingMarker.slice(existingMarker.indexOf('(')+1,existingMarker.indexOf(')'));
const code=stripTypeScriptTypes('function run(logger,branchConfig,config,branchExists,unpendRequested){\n'+fragment+
 '\n return null;}',{mode:'transform'});
const create=new Function(code+'\n;return run;')();
const existing=new Function('config','unpendRequested','return ('+condition+');');
const result=rows.map(r=>({name:r.name,create_pending:create(logger,{pendingChecks:r.pending},{branchName:r.name},false,false)?.result==='pending',
    existing_pending:existing({pendingChecks:r.pending},false)}));
console.log(JSON.stringify({result}));
"""


def actual_source(reference,points):
    proc=subprocess.run(["node","--permission","--allow-fs-read=.","--input-type=module","-e",PROBE],
        cwd=reference,env={"PATH":os.environ["PATH"],"RENOVATE_X_IGNORE_RE2":"true","LOG_LEVEL":"fatal"},
        input=json.dumps(points).encode(),capture_output=True,timeout=60)
    if proc.returncode:
        raise ValueError("fixed ordinary pending source conditional failed: "+proc.stderr.decode(errors="replace")[-2000:])
    equal(load(proc.stdout)["result"],[dict(name=r["name"],create_pending=r["pending"],existing_pending=r["pending"])for r in points])
    return len(points)


def check_snapshot(fixture,scope,control,scenario,mode):
    project=scope["project"];base=scope["local_base"];p=fixture["projects"][project];receipt=p["expected_pin_receipt"]
    mixed=scenario=="mixed_age"
    desired=[copy.deepcopy(pair["group"])for pair in scope["pairs"]]
    if mode=="create" and mixed:desired.append(copy.deepcopy(control["unrepresented_group"]))
    if mode=="existing":desired=desired[:2]
    req=dict(base=base,complete=True,desired=desired,open=[],created_last_hour=0,
        policy=dict(dependencyDashboard=True,automerge=False,prConcurrentLimit=0,prHourlyLimit=0,
                    rebaseWhenBehind=mode=="existing"),
        repository_lifecycle_policy=dict(base=base,config=p["profile"]["config"],config_sha256=receipt["config_sha256"]),
        source_internal_checks=dict(candidate_request=candidate(fixture,project,scenario,scope["source_base"]),
            expected_observation_sha256=scope[scenario+"_observation_sha256"],complete=True,ordinary_unpend_request_absent=True))
    if mode=="existing":
        first,second=desired
        prior=copy.deepcopy(first);prior["updates"][0]["dep"]["current"]=control["existing_prior_current"]
        req["open"]=[dict(number=7,group=prior,head=control["head"],bot_owned=True,manually_edited=False),
                      dict(number=8,group=second,head=control["head"],bot_owned=True,manually_edited=False)]
        req["checks"]=[dict(number=8,head=control["head"],base=base,behind=True,required_checks_passed=True,
            mergeable=True,reviews_satisfied=True,draft=False)]
    return req


def app_table():
    return checked(ROOT/"src/planner/operations/composite/original_app_internal_checks_data.json",APP_TABLE_SHA)


def app_point(project,scenario):
    scope,=[s for s in app_table()["scopes"]if s["project"]==project]
    point,=[p for p in scope["scenarios"]if p["scenario"]==scenario]
    return point


def summary(scope,scenario):
    point=app_point(scope["project"],scenario)
    return dict(status="reviewed_finite_ordinary",source_observation_sha256=point["observation_sha256"],
        source_scenario=scenario,source_branch_count=point["source_branch_count"],
        source_pending_count=point["source_pending_count"],source_roster_order=point["source_roster_order"],
        represented_app_groups=len(point["groups"]),represented_app_members=sum(len(g["members"])for g in point["groups"]),
        unrepresented_source_branches=point["unrepresented"],
        unrepresented_pending_branches=[b["source_branch"]for b in point["unrepresented"]if b["source_pending"]],
        actual_registry_verified=False,executable=False,complete_source_dashboard=False)


def native(binary,fixture,table,controls):
    counts=dict(snapshots=0,ready_groups=0,pending_groups=0,unrepresented_groups=0,existing_ready=0,existing_pending=0)
    for scope,control in zip(table["scopes"],controls,strict=True):
        equal(scope["project"],control["project"])
        for scenario in ("all_ready","mixed_age"):
            point=app_point(scope["project"],scenario)
            pairs={g["group"]["name"]:g for g in point["groups"]}
            for mode in ("create","existing"):
                req=check_snapshot(fixture,scope,control,scenario,mode)
                report=evaluate(binary,req)
                equal(report.pop("source_internal_checks_summary"),summary(scope,scenario))
                equal(report["dashboard_update"],None)
                old=copy.deepcopy(req);old.pop("source_internal_checks")
                prior=evaluate(binary,old)
                if mode=="existing":equal(sorted(r["action"]for r in prior["decisions"]),["rebase","update"])
                # Ready groups consume existing quota in their normal order;
                # earlier pending Groups do not consume a creation slot.
                ready_old=copy.deepcopy(old)
                ready_old["desired"]=[g for g in old["desired"] if g["name"] in pairs and not pairs[g["name"]]["pending"]]
                previous={r["group"]:r for r in evaluate(binary,ready_old)["decisions"]}
                for item in report["decisions"]:
                    name=item["group"];known=name in pairs
                    pending=pairs[name]["pending"] if known else None
                    equal(item.pop("source_internal_checks"),dict(status="pending" if pending else "ready" if known else "unrepresented",
                        source_observation_sha256=point["observation_sha256"],source_pending=pending,executable=False))
                    if pending is False:
                        equal(item,previous[name]);counts["existing_ready" if mode=="existing" else "ready_groups"]+=1
                    else:
                        equal(item["action"],"hold_checks")
                        counts["unrepresented_groups" if not known else "existing_pending" if mode=="existing" else "pending_groups"]+=1
                counts["snapshots"]+=1
    return counts

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--source-reference",action="store_true")
    p.add_argument("--binary",type=Path)
    p.add_argument("--freeze",type=Path)
    a=p.parse_args()
    fixture,table,source=fixtures(a.reference_root)
    points=source_points(table,source);ctrl=controls(table,source)
    summary=dict(expected_source_pairs=len(points),source_reference_cases=actual_source(a.reference_root,points) if a.source_reference else 0,
        native=native(a.binary.resolve(),fixture,table,ctrl) if a.binary else None,
        source_only=not a.source_reference and a.binary is None,external_operations=0)
    if a.freeze:
        raw=(json.dumps(dict(schema=1,original_fixture_sha256=RAW_SHA,source_table_sha256=TABLE_SHA,controls=ctrl),
            ensure_ascii=False,sort_keys=True,separators=(",",":"))+"\n").encode()
        a.freeze.write_bytes(raw);summary["control_fixture_sha256"]=sha(raw)
    print(json.dumps(summary,indent=2))


if __name__=="__main__":
    main()
