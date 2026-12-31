"""Ordinary lifecycle observations for three exact reviewed local ESLint branches.

Like the existing Pi callback, this deliberately distinguishes actual
incomplete original scope from scoped disposable single-branch ledger inputs.
No provider, external authorization, source worker or shared live plan.
"""
import copy
import gzip
from pathlib import Path
from best_practices_oracle import equal
from compare import load, require
from original_complete_tree_full_fixture import git
from original_pi_lifecycle_operations import evaluate, sha
from original_eslint_mixed_tree_pin_lifecycle_oracle import ACTION_COMMIT, ACTION_REF, SYNTHETIC_COMMIT

ROOT = Path(__file__).resolve().parents[1]
SOURCE_SHA = "271abdbe713514ed28d4726c70045dc576fae1d39f29c0aeacb4596439db7859"
HISTORICAL_SHA = "c933b53986a39e3e7d356aea8fa77796528bac1c40fcc5c5097e218acf92ad53"
POLICY_SHA = "9a16a24865f516ff47967a64f5f88487c2df97275cc5fc310ac7b7c92aa6776a"


def read_case(name, receipt):
    component = receipt["component"] if name == "historical" else receipt
    if name == "historical":
        raw = gzip.decompress((ROOT / "fixtures/original-complete-tree-source/historical-eslint-compare-versions.reference.json.gz").read_bytes())
        equal(sha(raw), HISTORICAL_SHA)
        doc = load(raw)
        equal([doc["source_commit"], doc["source_tree"], doc["public_historical_head"]],
              [component["source_base"], component["source_tree"], component["historical_head"]])
        return doc["source_report"]
    raw = gzip.decompress((ROOT / "fixtures/original-complete-tree-source/branch-witness.reference.json.gz").read_bytes())
    equal(sha(raw), SOURCE_SHA)
    project = load(raw)["results"]["eslint-plugin-with-tsc-error"]
    equal([project["commit"], project["tree"]], [component["source_base"], component["source_tree"]])
    case, = [r for r in project["branch_witness"] if r["scenario"] == "common_currents"]
    return case


def source_group(name, scope):
    receipt = scope["receipt"]
    component = receipt["component"] if name == "historical" else receipt
    equal(scope["observation"], component["source_observation_sha256"])
    case = read_case(name, receipt)
    branch, = [b for b in case["branches"] if b["name"] == receipt["source_branch"]]
    equal([branch["auto"], branch["platform"], branch["mode"], branch["pending"]],
          [False, True, "pr", False])
    updates, members, selected, action = [], [], [], None
    for index, row in enumerate(branch["members"]):
        flat, = [item for item in case["flattened"] if all(item[k] == v for k, v in row.items())]
        equal([flat["source_branch_name"], flat["source_automerge"], flat["source_platform_automerge"], flat["source_automerge_type"]],
              [branch["name"], False, True, "pr"])
        require(not row["pending"])
        dep = dict(file=row["file"], manager=row["manager"], datasource=row["datasource"],
                   name=row["name"], current=row["current_value"])
        target = row["value"]
        if row["manager"] == "github-actions":
            equal(name, "mixed")
            equal([index, row["name"], row["type"], row["current_value"], row["value"], row["digest"]],
                  [receipt["action_position"], receipt["action_name"], "pinDigest", ACTION_REF, ACTION_REF, SYNTHETIC_COMMIT])
            equal([receipt["action_ref"], receipt["action_commit"], receipt["action_commit_readback_observed"]],
                  [ACTION_REF, ACTION_COMMIT, True])
            # Group.next represents the exact target literal. The source
            # value/tag remains v1, but a v1→v1 ledger would lose the real
            # observed digest identity. Keep both separate in the report.
            target = receipt["action_commit"]
            action = dict(source_ref=row["value"], observed_digest=target,
                          workflow_sha256=receipt["candidate_workflow_sha256"])
        else:
            equal([row["manager"], row["datasource"], row["file"], row["digest"]],
                  ["npm", "npm", "package.json", None])
            selected.append([row["name"], row["current_value"], row["value"]])
        updates.append(dict(dep=dep, next=target))
        members.append(dict(**dep, next=target, automerge=False,
                            platform_automerge=True, automerge_type="pr"))
    if name == "historical":
        equal(selected, [[component["package"], component["old_value"], component["new_value"]]])
        equal(action, None)
    else:
        equal(selected, receipt["selected"])
        equal(len(selected), receipt["pins"])
        require((action is not None) == (name == "mixed"))
    equal(len(updates), len(members))
    return dict(name=branch["name"], updates=updates), members, action


def source_expectations(scopes):
    result = {}
    for name, scope in scopes.items():
        group, members, action = source_group(name, scope)
        result[name] = dict(source_branch=group["name"], source_members=len(members),
                            source_observation_sha256=scope["observation"],
                            actual_action_projection=action, source_automerge=False,
                            source_platform_automerge=True, source_automerge_type="pr",
                            common_live_source_plan=False)
    return result


def observe(binary, repo, name, scope):
    receipt = scope["receipt"]
    component = receipt["component"] if name == "historical" else receipt
    equal([receipt["remote_stage"], receipt["whole_artifact_complete"]], [False, False])
    base, head, target_tree = receipt["local_base"], scope["commit"], scope["target"]
    equal([git(repo, "rev-parse", "HEAD").decode().strip(),
           git(repo, "rev-parse", scope["branch"]).decode().strip(),
           git(repo, "rev-parse", head + "^{tree}").decode().strip()],
          [base, head, target_tree])
    config = git(repo, "show", base + ":renovate.json5")
    equal([sha(config), component["config_sha256"]], [POLICY_SHA, POLICY_SHA])
    if name == "mixed":
        equal(sha(git(repo, "show", head + ":" + receipt["workflow_path"])), receipt["candidate_workflow_sha256"])
    group, members, action = source_group(name, scope)
    source_branch = group["name"]
    snapshot = dict(base=base, complete=False, desired=[group], open=[],
                    policy=dict(dependencyDashboard=True, automerge=False, prConcurrentLimit=0, prHourlyLimit=0),
                    repository_lifecycle_policy=dict(base=base, config=config.decode(), config_sha256=POLICY_SHA),
                    group_merge_intents=[dict(base=base, group=source_branch, members=members)],
                    created_last_hour=0)
    decisions = {}

    def case(label, expected, **changes):
        state = copy.deepcopy(snapshot)
        state.update(changes)
        if not state["desired"]:
            state["group_merge_intents"] = []
        report = evaluate(binary, repo, state)
        equal([report["expected_base"], len(report["decisions"])], [base, 1])
        item = report["decisions"][0]
        equal([item["group"], item["action"]], [source_branch, expected])
        if state["desired"]:
            equal(item["merge_intent"], dict(status="member_opt_out", mode=None))
        decisions[label] = expected
        return report

    incomplete = case("actual_original_incomplete", "hold_incomplete")
    equal(incomplete["dashboard_update"], None)
    create = case("scoped_create", "create", complete=True)
    equal(create["dashboard_update"][0]["number"], None)
    # The exact ESLint config's hourly limit is zero (unlimited), not Pi's
    # default two. Only a separate deliberately bounded synthetic trusted
    # adapter ledger applies the stricter quota below.
    case("scoped_source_zero_hourly_limit", "create", complete=True, created_last_hour=2)
    trusted = dict(snapshot["policy"], prHourlyLimit=2)
    quota = case("scoped_trusted_hourly_limit", "hold_quota", complete=True,
                 created_last_hour=2, policy=trusted)
    require(quota["dashboard_update"][0]["waiting_for_quota"])
    pr = dict(number=7, group=group, head=head, bot_owned=True, manually_edited=False)
    existing = case("scoped_existing", "unchanged", complete=True, open=[pr], created_last_hour=1)
    equal(existing["decisions"][0]["expected_head"], head)
    repeat = case("scoped_idempotent_dashboard", "unchanged", complete=True, open=[pr],
                  dashboard=existing["dashboard_update"], created_last_hour=1)
    equal(repeat["dashboard_update"], None)
    case("scoped_cleanup_intent", "close", complete=True, open=[pr], desired=[])
    case("incomplete_existing", "hold_incomplete", open=[pr])
    return dict(source_branch=source_branch, source_observation_sha256=scope["observation"],
                local_base=base, local_commit=head, local_tree=target_tree, source_members=len(members),
                action_projection=action, source_merge_requested=False, source_hourly_limit_zero=True,
                whole_artifact_complete=False, scoped_synthetic_ledger=True,
                common_live_source_plan=False, remote_stage=False, real_remote_operations=0,
                decisions=decisions)
