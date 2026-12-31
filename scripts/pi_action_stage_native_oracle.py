"""Same-basis original Pi finite Actions branch comparison, no artifact writes."""
import argparse
import copy
from datetime import datetime
import json
from pathlib import Path
import subprocess
import sys

from best_practices_oracle import PI, ROOT, WORKFLOW, equal
from best_practices_composite_oracle import digest
from compare import REVISION, load, require
from group_merge_oracle import BASE
from pi_action_candidate_scope_oracle import capture, NOW, SCENARIOS
from public_corpus import read_files
from public_pi_digest import ACTIONS, AGE


def unix(timestamp):
    return None if timestamp is None else int(datetime.fromisoformat(timestamp.replace('Z','+00:00')).timestamp())


def request(files,reference,scenario,recommended):
    lock="pnpm-lock.yaml";rule_text=reference["raw_rules_text"]
    basis=dict(base=BASE,config_sha256=digest(files["renovate.json5"]),manifest_sha256=digest(files["package.json"]),
        lock_path=lock,lock_sha256=digest(files[lock]),rules_sha256=digest(rule_text),recommended_groups_sha256=digest(recommended))
    workflow_hash=digest(files[WORKFLOW]);equal(workflow_hash,reference["workflow_sha256"])
    return dict(schema=1,profile=dict(basis=dict(basis),config=files["renovate.json5"],manifest=files["package.json"],lock=files[lock],rules=rule_text,recommended_groups=recommended),
        workflow=dict(basis=dict(basis),path=WORKFLOW,contents=files[WORKFLOW],sha256=workflow_hash),
        observed=dict(basis=dict(basis),workflow_sha256=workflow_hash,origin="synthetic_finite",now=NOW,
          actions=[dict(name=row["name"],tag=row["tag"],current_digest=row["current_digest"],source=dict(status="observed",url=row["source_url"]),
          releases=[dict(tag=r["version"],digest=r["newDigest"],published=unix(r.get("releaseTimestamp"))) for r in row["released"]]) for row in scenario["lookups"]]),
        trusted=dict(workflow_sha256=workflow_hash,policy=dict(basis=dict(basis),automerge=True,runtime="pnpm",runtime_version="12.26.0",allowed_options=[],
          dashboard=True,approval_required=False,concurrent_limit=3,hourly_limit=1,open_prs=2,created_this_hour=0)))


def invoke(binary,payload,valid=True):
    p=subprocess.run([binary,"inspect-best-practices-action-stage"],input=json.dumps(payload).encode(),env={},capture_output=True,timeout=20)
    if not valid:require(p.returncode!=0 and not p.stdout);return None
    require(p.returncode==0 and not p.stderr);return load(p.stdout)


def valid_sha(value):return isinstance(value,str) and len(value)==64 and all(c in '0123456789abcdef' for c in value)


def compare_lookup(actual,source,flat):
    equal([actual["kind"],actual["bucket"],actual["new_tag"],actual["new_digest"],actual["pending"],actual["pending_versions"]],
          [source["type"],source["bucket"],source["new_value"],source["new_digest"],source["pending"],source["pending_versions"]])
    equal([actual["flattened_branch_name"],actual["flattened_group_name"]],[flat["branch"],flat["group"]])


def safe(report,payload):
    equal(report["basis"],payload["profile"]["basis"]);equal(report["workflow_sha256"],payload["workflow"]["sha256"])
    equal([report["scope"],report["origin"],report["now"]],["original_pi_pinned_action_stage","synthetic_finite",NOW])
    require(report["old_workflow_pins_checked"] and valid_sha(report["identity_sha256"]))
    require(not any(report[k] for k in ("full_config_supported","full_repository_plan","actual_target_commit_availability_verified","registry_availability_verified","artifact_complete","executable")))
    require(all(not b["executable"] and valid_sha(b["identity_sha256"]) for b in report["source_branch_reviews"]))


def compare(report,payload,scenario):
    safe(report,payload)
    require(report["finite_lookup_and_membership_complete"])
    source={r["name"]:r for r in scenario["lookups"]};flat={(u["name"],u["type"]):u for u in scenario["flattened"]}
    actual={r["pin"]["name"]:r for r in report["actions"]};require(set(actual)==set(source))
    for name,row in actual.items():
        s=source[name];equal(row["pin"],dict(name=name,tag=s["tag"],digest=s["current_digest"]))
        equal([row["source_status"],row["source_url"],row["status"]],["observed_present",s["source_url"],"finite_lookup_complete"])
        policies={p["kind"]:p for p in row["policies"]};require(set(policies)=={"patch","minor","major","digest"})
        for k,p in policies.items():
            require(p["supported"] and p["coverage"]["candidate_complete"])
            equal([p["effective_age_seconds"],p["group_name"],p["source_automerge"],p["source_platform_automerge"],p["source_automerge_type"]],
                [AGE,None if k=="major" else "github-actions non-major updates",True,False,"pr"])
        for p in s["effective"]:
            checked=policies[p["type"]];equal([checked["effective_age_seconds"],checked["group_name"],checked["source_automerge"],checked["source_platform_automerge"],checked["source_automerge_type"]],
                [p["age_seconds"],p["group"],p["auto"],p["platform"],p["mode"]])
        expected_candidates=[]
        current=tuple(map(int,s["tag"][1:].split('.')))
        for r in s["released"]:
            version=tuple(map(int,r["version"][1:].split('.')))
            if version>current:kind="major" if version[0]!=current[0] else "minor" if version[1]!=current[1] else "patch"
            elif version==current and r["newDigest"]!=s["current_digest"]:kind="digest"
            else:continue
            published=unix(r.get("releaseTimestamp"));pending=published is None or NOW-published<AGE
            expected_candidates.append(dict(kind=kind,tag=r["version"],digest=r["newDigest"],published=published,pending=pending))
        equal(sorted(row["candidates"],key=lambda r:(r["kind"],r["tag"])),sorted(expected_candidates,key=lambda r:(r["kind"],r["tag"])))
        equal(len(row["lookup_proposals"]),len(s["updates"]))
        for a,b in zip(row["lookup_proposals"],s["updates"],strict=True):compare_lookup(a,b,flat[(name,b["type"])])
    expected={b["name"]:b for b in scenario["branches"]};result={b["name"]:b for b in report["source_branch_reviews"]};require(set(expected)==set(result))
    for name,b in result.items():
        e=expected[name];equal([b["presentation_group_name"],b["group_slug"],b["source_pending"],b["minimum_group_size"],b["source_automerge"],b["source_platform_automerge"],b["source_automerge_type"]],
          [e["group"],e["slug"],e["pending"],e["minimum_group_size"],e["auto"],e["platform"],e["mode"]]);require(b["finite_membership_complete"])
        expected_intent=None if e["pending"] else dict(status="requested" if payload["trusted"]["policy"]["automerge"] else "disabled_by_trusted_policy",mode="renovo_managed_pr")
        equal(b["merge_preview"],expected_intent);equal(len(b["members"]),len(e["members"]))
        for a,u in zip(b["members"],e["members"],strict=True):
            equal([a["name"],a["current_tag"],a["current_digest"]],[u["name"],source[u["name"]]["tag"],source[u["name"]]["current_digest"]]);compare_lookup(a["lookup"],u,flat[(u["name"],u["type"])])
    return sum(len(r["lookup_proposals"]) for r in actual.values()),len(result),sum(len(b["members"]) for b in result.values())


def rehash_profile(q,key,text):
    q["profile"][key]=text
    field=dict(config="config_sha256",manifest="manifest_sha256",lock="lock_sha256",rules="rules_sha256")[key]
    for part in (q["profile"],q["workflow"],q["observed"],q["trusted"]["policy"]):part["basis"][field]=digest(text)


def native(root,public,binary,reference):
    inventory=load((ROOT/"fixtures/public-corpus.json").read_bytes())
    files=read_files(public/PI,inventory[PI]["files"]);recommended=(root/"lib/data/monorepo.json").read_text()
    lookup=branches=members=negative=0;identities=set()
    for scenario in reference["reports"]:
        p=request(files,reference,scenario,recommended);report=invoke(binary,p);n,b,m=compare(report,p,scenario);lookup+=n;branches+=b;members+=m
        require(report["identity_sha256"] not in identities);identities.add(report["identity_sha256"])
    ready=next(s for s in reference["reports"] if s["scenario"]=="patch_and_major");base=request(files,reference,ready,recommended)
    verified=invoke(binary,base);copy_ident=invoke(binary,base);equal(copy_ident["identity_sha256"],verified["identity_sha256"])
    denied=copy.deepcopy(base);denied["trusted"]["policy"]["automerge"]=False;out=invoke(binary,denied);compare(out,denied,ready);require(out["identity_sha256"]!=verified["identity_sha256"])
    for kind in ("workflow","observed_hash","trusted_hash","basis","trusted_basis","wrong_pin","wrong_tag","duplicate_release","invalid_digest","invalid_tag","too_late","url","extra_action","missing_action","unobserved_source","missing_current","bad_lock","config","rules"):
        q=copy.deepcopy(base);a=q["observed"]["actions"][0]
        if kind=="workflow":
            q["workflow"]["contents"]+="\n";h=digest(q["workflow"]["contents"]);q["workflow"]["sha256"]=h;q["observed"]["workflow_sha256"]=h;q["trusted"]["workflow_sha256"]=h
        elif kind=="observed_hash":q["observed"]["workflow_sha256"]="1"*64
        elif kind=="trusted_hash":q["trusted"]["workflow_sha256"]="1"*64
        elif kind=="basis":q["observed"]["basis"]["base"]="b"*40
        elif kind=="trusted_basis":q["trusted"]["policy"]["basis"]["base"]="b"*40
        elif kind=="wrong_pin":a["current_digest"]="1"*40
        elif kind=="wrong_tag":a["tag"]="v1.0.0"
        elif kind=="duplicate_release":a["releases"].append(copy.deepcopy(a["releases"][0]))
        elif kind=="invalid_digest":a["releases"][0]["digest"]="invalid"
        elif kind=="invalid_tag":a["releases"][0]["tag"]="v1"
        elif kind=="too_late":a["releases"][0]["published"]=253402300800
        elif kind=="url":a["source"]["url"]="https://github.com/other/example"
        elif kind=="extra_action":a["name"]="example/tool";a["source"]["url"]="https://github.com/example/tool"
        elif kind=="missing_action":q["observed"]["actions"].pop(0)
        elif kind=="unobserved_source":a["source"]={"status":"unobserved"}
        elif kind=="missing_current":a["releases"]=[r for r in a["releases"] if r["tag"]!=a["tag"]]
        elif kind=="bad_lock":rehash_profile(q,"lock","invalid lock\n")
        elif kind=="config":rehash_profile(q,"config",q["profile"]["config"]+"\n")
        elif kind=="rules":rehash_profile(q,"rules",q["profile"]["rules"]+" ")
        if kind in ("missing_action","unobserved_source","missing_current"):
            out=invoke(binary,q);safe(out,q);require(not out["finite_lookup_and_membership_complete"] and all(not b["finite_membership_complete"] and b["merge_preview"] is None for b in out["source_branch_reviews"]))
        else:invoke(binary,q,valid=False)
        negative+=1
    return dict(revision=REVISION,original_pinned_actions=len(ACTIONS),scenarios=len(SCENARIOS),lookup_proposals=lookup,source_branches=branches,source_members=members,
                trusted_policy_controls=1,negative_controls=negative,source_native_differences=0,target_availability_verified=False,artifact_complete=False,executable=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("root",type=Path);p.add_argument("public",type=Path);p.add_argument("--binary",type=Path,required=True);a=p.parse_args()
    try:print(json.dumps(native(a.root,a.public,a.binary.resolve(strict=True),capture(a.root,a.public)),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit("fixed original Pi Action stage source/native comparison failed")

if __name__=='__main__':main()
