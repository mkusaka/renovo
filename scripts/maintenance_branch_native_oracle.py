"""Compare the same-basis source maintenance branch intent, not lock mutation."""
import argparse
import copy
from datetime import datetime
import json
from pathlib import Path
import subprocess
import sys

from best_practices_composite_oracle import PROFILES, ROOT, BASE
from best_practices_oracle import ESLINT, PI, equal
from compare import REVISION, load, require
from maintenance_branch_intent_oracle import capture, digest, INSTANTS
from public_corpus import read_files


def request_for(project, files, catalog, recommended, when):
    profile=PROFILES[project]
    basis=dict(base=BASE,config_sha256=digest(files["renovate.json5"]),manifest_sha256=digest(files["package.json"]),
               lock_path=profile["lock"],lock_sha256=digest(files[profile["lock"]]),rules_sha256=digest(catalog),
               recommended_groups_sha256=digest(recommended))
    return dict(schema=1,
                profile=dict(basis=dict(basis),config=files["renovate.json5"],manifest=files["package.json"],lock=files[profile["lock"]],
                             rules=catalog,recommended_groups=recommended),
                observed=dict(basis=dict(basis),origin="synthetic_finite",now=int(datetime.fromisoformat(when).timestamp())),
                trusted=dict(basis=dict(basis),automerge=True,runtime=profile["runtime"],runtime_version=profile["runtime_version"],
                             allowed_options=["yarnDedupeHighest"],dashboard=True,approval_required=False,concurrent_limit=3,
                             hourly_limit=1,open_prs=2,created_this_hour=0))


def invoke(binary,request,valid=True):
    proc=subprocess.run([binary,"inspect-best-practices-maintenance-branch"],input=json.dumps(request).encode(),env={},capture_output=True,timeout=15)
    if not valid:
        require(proc.returncode!=0 and not proc.stdout)
        return None
    require(proc.returncode==0 and not proc.stderr)
    return load(proc.stdout)


def compare(project,row,report,request,clock_index):
    source=row["branches"][0];proposal=report["proposal"];trace=row["trace"]
    equal(report["basis"],request["profile"]["basis"]);equal(report["now"],request["observed"]["now"])
    equal(report["origin"],"synthetic_finite");equal(report["scope"],"maintenance_branch")
    require(report["finite_maintenance_policy_complete"] and report["source_proposal"] and report["old_lock_graph_checked"])
    require(not any(report[k] for k in ("full_config_supported","full_repository_plan","registry_availability_verified","artifact_complete","executable")))
    equal(report["inventory"],"yarn" if project==ESLINT else "pnpm")
    equal(report["package_rule_non_matches"],trace["known_no_match"])
    equal([report["matched_package_rule_count_first_pass"],report["matched_package_rule_count_second_pass"]],[len(trace["first"]),len(trace["second"])])
    equal(proposal["branch_name"],source["branch"]);equal(proposal["manager"],"npm");equal(proposal["package_file"],"package.json")
    equal(proposal["update_type"],"lockFileMaintenance");require(proposal["is_lock_file_maintenance"])
    require(all(proposal[k] is None for k in ("dependency_name","datasource","new_value","new_version","candidate_group","presentation_group")))
    equal(proposal["source_schedule"],source["schedule"]);equal(proposal["source_timezone"],source["timezone"])
    equal(proposal["schedule_window"],"inside_window" if source["scheduled"][clock_index] else "outside_window")
    equal(proposal["source_update_not_scheduled"],source["update_not_scheduled"]);equal(proposal["source_recreate_when"],source["recreate_when"])
    equal([proposal["source_automerge"],proposal["source_platform_automerge"],proposal["source_automerge_type"],proposal["source_dashboard_approval"],proposal["source_pr_approval"]],
          [source["automerge"],source["platform"],source["type"],source["dashboard_approval"],source["pr_approval"]])
    expected_status="member_opt_out" if not source["automerge"] else "requested" if request["trusted"]["automerge"] else "disabled_by_trusted_policy"
    expected_mode=("platform_native_pr" if source["platform"] else "renovo_managed_pr") if expected_status in ("requested","disabled_by_trusted_policy") else None
    equal(proposal["merge_preview"],dict(status=expected_status,mode=expected_mode))
    equal(proposal["age"],dict(configured_minimum_age_seconds=7*86400,manager_floor_seconds=3*86400,manager_sync=False,
          synchronized_minimum_age_seconds=None,actual_manager_age_enforced=None,actual_manager_enforcement_verified=False))
    require(source["passed_manager_age_ms"] is None and source["min_age_package_manager_sync"] is False)
    equal([o["name"] for o in proposal["post_update_options"]],source["options"])
    for option in proposal["post_update_options"]:
        equal(option["intersects_trusted_policy"],option["name"] in request["trusted"]["allowed_options"])
        require(not option["maintenance_worker_verified"] and not option["executable"])
    equal([proposal["lock_path"],proposal["runtime"],proposal["runtime_version"]],
          [request["profile"]["basis"]["lock_path"],request["trusted"]["runtime"],request["trusted"]["runtime_version"]])
    require(not any(proposal[k] for k in ("existing_branch_state_observed","ordinary_branch_collisions_checked","executable")))
    quota=report["root_policy"]
    equal([quota["repository_concurrent_limit"],quota["repository_hourly_limit"]],[source["concurrent"],source["hourly"]])
    require(quota["room_for_one"] and not quota["approval_required"] and not quota["executable"])
    return report["identity_sha256"]


def update_digest(request, field, text):
    request["profile"][field]=text
    key={"config":"config_sha256","manifest":"manifest_sha256","lock":"lock_sha256","rules":"rules_sha256"}[field]
    for scope in ("profile","observed","trusted"):
        request[scope]["basis"][key]=digest(text)


def native(root,public,binary,reference):
    inventory=load((ROOT/"fixtures/public-corpus.json").read_bytes())
    recommended=(root/"lib/data/monorepo.json").read_text()
    cases={r["id"]:r for r in reference["source_rows"]}
    positives=negative=trust_controls=0
    for project in (ESLINT,PI):
        row=cases[project]
        files=read_files(public/project,inventory[project]["files"])
        identities=set()
        for i,when in enumerate(INSTANTS):
            request=request_for(project,files,row["catalog_text"],recommended,when)
            report=invoke(binary,request)
            identity=compare(project,row,report,request,i)
            require(identity not in identities and len(identity)==64 and all(c in "0123456789abcdef" for c in identity));identities.add(identity);positives+=1
        # A source proposal remains visible under denial; the reviewed source
        # flag is not changed by trusted merge/worker policy or schedule.
        original=request_for(project,files,row["catalog_text"],recommended,INSTANTS[5])
        before=invoke(binary,original);equal(invoke(binary,original)["identity_sha256"],before["identity_sha256"])
        denied=copy.deepcopy(original);denied["trusted"]["automerge"]=False;denied["trusted"]["allowed_options"]=[]
        report=invoke(binary,denied);compare(project,row,report,denied,5)
        require(report["identity_sha256"]!=before["identity_sha256"] and report["trusted_sha256"]!=before["trusted_sha256"]);trust_controls+=1
        # Broken, contradictory, arbitrary and unbound inputs cannot become
        # a maintenance proposal or a synthetic matching dependency.
        controls=[]
        q=copy.deepcopy(original);q["observed"]["basis"]["base"]="b"*40;controls.append(q)
        q=copy.deepcopy(original);q["trusted"]["basis"]["base"]="b"*40;controls.append(q)
        q=copy.deepcopy(original);q["observed"]["now"]=253402300800;controls.append(q)
        q=copy.deepcopy(original);q["observed"]["declarations"]=[];controls.append(q)
        q=copy.deepcopy(original);update_digest(q,"config",q["profile"]["config"]+"\n");controls.append(q)
        q=copy.deepcopy(original);update_digest(q,"rules",q["profile"]["rules"]+" ");controls.append(q)
        q=copy.deepcopy(original);update_digest(q,"lock","not a lock graph\n");controls.append(q)
        q=copy.deepcopy(original);manifest=load(q["profile"]["manifest"].encode());manifest["workspaces"]=["packages/*"];update_digest(q,"manifest",json.dumps(manifest));controls.append(q)
        q=copy.deepcopy(original);q["trusted"]["runtime"]="pnpm" if project==ESLINT else "yarn_classic";controls.append(q)
        q=copy.deepcopy(original);q["trusted"]["allowed_options"]=["unreviewedOption"];controls.append(q)
        # The exact other original lock graph is independently valid but is
        # not the reviewed original lock family for this raw profile.
        other=PI if project==ESLINT else ESLINT
        other_files=read_files(public/other,inventory[other]["files"])
        q=request_for(other,other_files,cases[other]["catalog_text"],recommended,INSTANTS[5]);update_digest(q,"config",files["renovate.json5"]);update_digest(q,"rules",row["catalog_text"]);controls.append(q)
        for q in controls:invoke(binary,q,valid=False);negative+=1
    return dict(revision=REVISION,original_profiles=2,schedule_checks=positives,trusted_policy_controls=trust_controls,
                negative_controls=negative,source_native_differences=0,old_lock_graph_checked=True,artifact_complete=False,executable=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("root",type=Path);p.add_argument("public",type=Path);p.add_argument("--binary",type=Path,required=True);a=p.parse_args()
    try:print(json.dumps(native(a.root,a.public,a.binary.resolve(strict=True),capture(a.root,a.public)),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit("fixed maintenance branch source/native comparison failed")

if __name__=='__main__':main()
