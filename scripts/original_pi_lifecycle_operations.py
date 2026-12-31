"""Ordinary lifecycle intents tied to a reviewed disposable original Pi branch.

No transport, remote SCM, package runtime or approval issuance. The complete
snapshot cases are a deliberately scoped synthetic single-branch ledger;
the real full original plan remains incomplete for artifact/operation scope.
"""
import copy
import gzip
import hashlib
import json
import os
from pathlib import Path
import subprocess

from compare import load, require
from original_complete_tree_full_fixture import git

ROOT = Path(__file__).resolve().parents[1]
SOURCE_SHA = "271abdbe713514ed28d4726c70045dc576fae1d39f29c0aeacb4596439db7859"
SOURCE_BRANCH = "renovate/pin-dependencies"


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def source_group(approved):
    raw = gzip.decompress((ROOT/"fixtures/original-complete-tree-source/branch-witness.reference.json.gz").read_bytes())
    require(sha(raw)==SOURCE_SHA)
    project = load(raw)["results"]["pi-speed-mode"]
    require(project["commit"]==approved["source_base"] and project["tree"]==approved["source_tree"])
    cases = [r for r in project["branch_witness"] if r["scenario"]=="common_currents"]
    require(len(cases)==1)
    branches = [r for r in cases[0]["branches"] if r["name"]==SOURCE_BRANCH]
    require(len(branches)==1)
    branch = branches[0]
    require(branch["auto"] is True and branch["platform"] is False and branch["mode"]=="pr"
            and branch["pending"] is False)
    require(approved["source_branch"]==SOURCE_BRANCH)
    require([[r["name"],r["current_value"],r["value"]] for r in branch["members"]]==approved["selected"])
    updates = []
    members = []
    for row in branch["members"]:
        require(row["manager"]=="npm" and row["file"]=="package.json" and row["type"]=="pin"
                and row["dep_type"]=="devDependencies")
        dep=dict(file=row["file"],manager=row["manager"],datasource="npm",name=row["name"],current=row["current_value"])
        updates.append(dict(dep=dep,next=row["value"]))
        members.append(dict(**dep,next=row["value"],automerge=branch["auto"],
                            platform_automerge=branch["platform"],automerge_type=branch["mode"]))
    require(len(updates)==approved["pins"]==3)
    return dict(name=SOURCE_BRANCH,updates=updates),members


def evaluate(binary, repo, snapshot):
    r = subprocess.run([str(binary),"lifecycle"],input=json.dumps(snapshot).encode(),env={},cwd=repo,
                       capture_output=True,check=True,timeout=20)
    require(not r.stderr)
    return load(r.stdout)


def observe(binary, repo, approved, exact, target_tree):
    """Called only after the exact typed local branch stage check succeeded."""
    require(approved["remote_stage"] is False and approved["whole_artifact_complete"] is False)
    require(exact["remote_stage"] is False and exact["whole_artifact_complete"] is False)
    local = exact["local"]
    base,head = approved["local_base"],local["commit"]
    require(git(repo,"rev-parse","HEAD").decode().strip()==base)
    require(git(repo,"rev-parse","refs/heads/"+local["branch"]).decode().strip()==head)
    require(git(repo,"rev-parse",head+"^{tree}").decode().strip()==target_tree)
    config = git(repo,"show",base+":renovate.json5")
    require(sha(config)==approved["config_sha256"])
    group,members = source_group(approved)
    scope=[dict(base=base,group=SOURCE_BRANCH,members=members)]
    snapshot=dict(base=base,complete=False,desired=[group],open=[],
                  policy=dict(dependencyDashboard=True,automerge=False,
                              prConcurrentLimit=0,prHourlyLimit=0),
                  repository_lifecycle_policy=dict(base=base,config=config.decode(),
                                                   config_sha256=approved["config_sha256"]),
                  group_merge_intents=scope,created_last_hour=0)
    decisions={}
    def case(name, expected, **changes):
        state=copy.deepcopy(snapshot);state.update(changes)
        if not state["desired"]:
            state["group_merge_intents"]=[]
        report=evaluate(binary,repo,state)
        require(report["expected_base"]==base and len(report["decisions"])==1)
        item=report["decisions"][0]
        require(item["group"]==SOURCE_BRANCH and item["action"]==expected)
        if state["desired"]:
            require(item["merge_intent"]==dict(status="disabled_by_trusted_policy",mode="renovo_managed_pr"))
        decisions[name]=expected
        return report
    # Actual whole artifact completeness is false; no intent to write.
    incomplete=case("actual_original_incomplete","hold_incomplete")
    require(incomplete["dashboard_update"] is None)
    # The following snapshots are deliberately one-branch, disposable
    # ledger observations, not assertions of complete original scope.
    create=case("scoped_create","create",complete=True)
    require(create["dashboard_update"][0]["number"] is None)
    quota=case("scoped_hourly_limit","hold_quota",complete=True,created_last_hour=2)
    require(quota["dashboard_update"][0]["waiting_for_quota"])
    pr=dict(number=7,group=group,head=head,bot_owned=True,manually_edited=False)
    existing=case("scoped_existing","unchanged",complete=True,open=[pr],created_last_hour=1)
    require(existing["decisions"][0]["expected_head"]==head)
    repeat=case("scoped_idempotent_dashboard","unchanged",complete=True,open=[pr],
                dashboard=existing["dashboard_update"],created_last_hour=1)
    require(repeat["dashboard_update"] is None)
    case("scoped_cleanup_intent","close",complete=True,open=[pr],desired=[])
    case("incomplete_existing","hold_incomplete",open=[pr])
    return dict(source_branch=SOURCE_BRANCH,local_base=base,local_commit=head,local_tree=target_tree,
                selected_pins=3,source_merge_requested=True,remote_stage=False,
                whole_artifact_complete=False,scoped_synthetic_ledger=True,
                real_remote_operations=0,decisions=decisions)
