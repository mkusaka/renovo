"""Complete original common-current readonly roster lifecycle controller.

Independent pinned source roster/literal witnesses and existing exact typed
local fixtures, no source runtime/worker/registry/remote operation. The mixed
observed Action receipt is deliberately separate from the baseline synthetic
source response. Every unverified source branch remains a visible held row.
"""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import tempfile
from best_practices_oracle import ESLINT, PI, equal
from compare import require
from original_complete_tree_full_fixture import checked, git, materialize
from original_complete_tree_source_oracle import read_prior
from original_complete_tree_candidates_native_oracle import fixture
from original_complete_tree_literals_native_oracle import SOURCE_SHA
from original_tree_pin_lifecycle_oracle import (
    expected as pi_expected, expected_tree as pi_tree, payload_for as pi_payload,
    invoke, refs, root_state,
)
from original_eslint_tree_pin_lifecycle_oracle import (
    expected as eslint_expected, expected_tree as eslint_tree, payload_for as eslint_payload,
)
from original_eslint_mixed_tree_pin_lifecycle_oracle import (
    expected as mixed_expected, payload_for as mixed_payload,
)
from original_pi_lifecycle_operations import SOURCE_SHA as BRANCH_SHA


PRESENTATION_SHA = "ad43171a9c377d25d9e88bf414a7aeb8f0755201d6eebb1902c48ad2f30206c6"
STATIC_BODY_SHA = "34f1c1785eea2783f3c2d8572a6e2e4ab6a7897ca1de89c0faac03f20b0a4253"


def compare_static_bodies(binary, repo, request, with_presentation):
    record = fixture("branch-static-body.reference.json", STATIC_BODY_SHA)
    equal(record["presentation_sha256"], PRESENTATION_SHA)
    equal(record["scenario"], "common_currents")
    require(record["static_template_only"] and record["synthetic_release_catalog"])
    require(not record["full_pr_body_checked"] and not record["dynamic_enrichment_checked"])
    project = record["projects"][with_presentation["project"]]
    equal([project["commit"], project["tree"]],
          [with_presentation["source_base"], with_presentation["source_tree"]])
    request = request | {"include_presentation": True, "include_static_pr_body": True}
    combined = invoke(binary, repo, "inspect-original-whole-lifecycle", request)
    for row, source in zip(combined["source_roster"], project["branches"], strict=True):
        equal(row["source_branch"], source["source_branch"])
        equal(row["presentation"]["metadata"]["pr_title"], source["pr_title"])
        equal(len(row["source_members"]), source["member_count"])
        equal(row.pop("static_pr_body"), dict(
            status="observed_static_template_only",
            local_body=source["local_body"], github_body=source["github_body"],
            dynamic_enrichment_checked=False, full_pr_body_checked=False, remote_stage=False,
            holds=["dynamic_pr_enrichment_unobserved", "existing_pr_context_unobserved",
                   "publication_not_authorized"]))
    # Simultaneous opt-ins must leave the original presentation intact.
    equal(combined, with_presentation)
    return 2 * len(project["branches"])


def compare_presentation(binary, repo, request, original):
    reference = fixture("branch-presentation.reference.json", PRESENTATION_SHA)
    equal(reference["branch_witness_sha256"], BRANCH_SHA)
    equal(reference["scenario"], "common_currents")
    expected = reference["projects"][original["project"]]
    equal([expected["commit"], expected["tree"]], [original["source_base"], original["source_tree"]])
    enriched = invoke(binary, repo, "inspect-original-whole-lifecycle", request | {"include_presentation": True})
    renderings = compare_static_bodies(binary, repo, request, enriched)
    members = 0
    for row, branch in zip(enriched["source_roster"], expected["branches"], strict=True):
        equal(row["source_branch"], branch["source_branch"])
        equal(row.pop("presentation"), dict(status="observed_source_metadata", metadata=branch,
                                             full_pr_body_checked=False, remote_stage=False))
        equal(len(row["source_members"]), len(branch["members"]))
        members += len(branch["members"])
    equal(members, original["source_flattened_count"])
    # Include every prior lifecycle field and the default wire shape.
    equal(enriched, original)
    return len(expected["branches"]), renderings


def expectations(root, tree, public, supplied, dedupe, observation, project):
    source, rows, files = checked(tree, public)[project]
    prior = read_prior(supplied)
    if project == PI:
        baseline = pi_payload(files, root, tree, prior, "common_currents")
        receipt, pair = pi_expected(files, baseline)
        components = [dict(kind="pi_pins", suffix="original-tree-pins", request=baseline,
                           receipt=receipt, target=pi_tree(rows, pair))]
    else:
        baseline = eslint_payload(files, root, tree, prior, "common_currents")
        receipt, pair = eslint_expected(files, baseline, dedupe)
        mixed = mixed_payload(files, root, tree, prior)
        mixed_receipt, mixed_pair = mixed_expected(files, mixed, dedupe, observation)
        components = [
            dict(kind="eslint_definitelytyped", suffix="original-eslint-tree-pins", request=baseline,
                 receipt=receipt, target=eslint_tree(rows, pair)),
            dict(kind="eslint_mixed", suffix="original-eslint-mixed-tree-pins", request=mixed,
                 receipt=mixed_receipt, target=eslint_tree(rows, mixed_pair)),
        ]
    branch_project = fixture("branch-witness.reference.json", BRANCH_SHA)["results"][project]
    literal_project = fixture("literal-artifacts.reference.json", SOURCE_SHA)["results"][project]
    equal([branch_project["commit"], branch_project["tree"]], [source["commit"], source["tree"]])
    source_case, = [c for c in branch_project["branch_witness"] if c["scenario"] == "common_currents"]
    literal_case, = [c for c in literal_project["branch_witness"] if c["scenario"] == "common_currents"]
    equal(source_case["branches"], literal_case["branches"])
    local_base = receipt["local_base"]
    by_branch = {c["receipt"]["source_branch"]: c for c in components}
    roster = []
    for branch, literal in zip(source_case["branches"], literal_case["source_literal_artifact_witness"], strict=True):
        equal(branch["name"], literal["branch"])
        members = []
        for row in branch["members"]:
            flat, = [p for p in source_case["flattened"] if all(p[k] == v for k, v in row.items())]
            members.append(flat)
        holds = ["whole_original_artifact_incomplete"]
        if branch["name"] in by_branch:
            holds.append("local_component_only")
        elif branch["name"] == "renovate/lock-file-maintenance":
            holds.append("maintenance_worker_unverified")
        elif branch["name"] == "renovate/github-actions-non-major-updates" and project == PI:
            require(not literal["source_literal_sequence_complete"])
            holds.extend(["source_literal_failure", "actual_digest_artifact_unverified"])
        elif branch["name"] == "renovate/jdx-jactionlint-replacement" and project == PI:
            holds.append("replacement_worker_unverified")
        else:
            raise ValueError("unexpected fixed source branch")
        roster.append(dict(source_branch=branch["name"], source_members=members,
                           source_literal_sequence_complete=literal["source_literal_sequence_complete"],
                           controller_action="hold_incomplete", holds=holds))
    equal([len(source_case["flattened"]), len(roster)], [7, 4] if project == PI else [13, 3])
    by_maintenance, = [r for r in roster if r["source_branch"] == "renovate/lock-file-maintenance"]
    maintenance_files = [r["file"] for r in by_maintenance["source_members"]]
    equal(maintenance_files, ["pnpm-workspace.yaml", "package.json"] if project == PI else ["package.json"])
    require(all(r["name"] is None and r["datasource"] is None and r["value"] is None for r in by_maintenance["source_members"]))
    # Fixed common-current clock and raw original trusted snapshot; independent
    # source maintenance weekly UTC schedule and owner facts already measured.
    now = baseline["candidate_request"]["observed"]["now"]
    clock = datetime.fromtimestamp(now, timezone.utc)
    equal(now, source_case["now"])
    quota = baseline["candidate_request"]["trusted"]["policy"]
    equal([quota["concurrent_limit"], quota["hourly_limit"], quota["open_prs"], quota["created_this_hour"]], [3, 1, 2, 0])
    baseline_observation = receipt["source_observation_sha256"]
    trusted_sha = receipt["source_trusted_sha256"]
    report = dict(project=project, source_base=source["commit"], source_tree=source["tree"], local_base=local_base,
                  baseline_observation_sha256=baseline_observation, baseline_trusted_sha256=trusted_sha,
                  source_flattened_count=len(source_case["flattened"]),
                  source_roster=roster, typed_component_count=len(components),
                  maintenance_source_package_files=maintenance_files,
                  maintenance_lock_owner="pnpm-lock.yaml" if project == PI else "yarn.lock",
                  maintenance_lock_owner_count=1,
                  quota_usage_scope="synthetic_review_observation_not_live_prs",
                  source_maintenance_window="inside_window" if clock.weekday() == 0 and clock.hour < 4 else "outside_window",
                  full_source_artifact_complete=False, common_live_source_plan=False,
                  actual_registry_verified=False, remote_stage=False)
    return source, rows, files, baseline, components, report


def compare_maintenance(project, actual, wanted, baseline):
    policy = baseline["candidate_request"]["trusted"]["policy"]
    basis = baseline["candidate_request"]["extraction"]["profile"]["basis"]
    equal(actual["basis"], basis)
    equal(actual["now"], baseline["candidate_request"]["observed"]["now"])
    equal(actual["inventory"], "pnpm" if project == PI else "yarn")
    require(actual["finite_maintenance_policy_complete"] and actual["source_proposal"] and actual["old_lock_graph_checked"])
    require(not any(actual[k] for k in ("full_config_supported", "full_repository_plan", "registry_availability_verified", "artifact_complete", "executable")))
    p = actual["proposal"]
    equal([p["branch_name"], p["schedule_window"], p["source_schedule"], p["source_timezone"]],
          ["renovate/lock-file-maintenance", wanted["source_maintenance_window"], ["* 0-3 * * 1"], "UTC"])
    equal([p["source_update_not_scheduled"], p["source_recreate_when"], p["source_dashboard_approval"], p["source_pr_approval"]],
          [True, "always", False, False])
    equal([p["source_automerge"], p["source_platform_automerge"], p["source_automerge_type"]],
          [True, False, "pr"] if project == PI else [False, True, "pr"])
    equal([p["lock_path"], p["runtime"], p["runtime_version"]],
          [wanted["maintenance_lock_owner"], policy["runtime"], policy["runtime_version"]])
    equal(p["age"], dict(configured_minimum_age_seconds=7*86400, manager_floor_seconds=3*86400,
                         manager_sync=False, synchronized_minimum_age_seconds=None,
                         actual_manager_age_enforced=None, actual_manager_enforcement_verified=False))
    equal([o["name"] for o in p["post_update_options"]], [] if project == PI else ["yarnDedupeHighest"])
    require(not any(o["maintenance_worker_verified"] or o["executable"] for o in p["post_update_options"]))
    equal(actual["root_policy"], dict(
        repository_concurrent_limit=10 if project == PI else 0,
        repository_hourly_limit=2 if project == PI else 0,
        trusted_concurrent_limit=3, trusted_hourly_limit=1, open_prs=2, created_this_hour=0,
        remaining_prs=1, room_for_one=True, dashboard_display_intent=True, approval_required=False,
        approval_conflict=False, executable=False))


def actual(root, tree, public, supplied, dedupe, observation, project, binary):
    source, rows, files, baseline, components, wanted = expectations(root, tree, public, supplied, dedupe, observation, project)
    if binary is None:
        return {k: v for k, v in wanted.items() if k != "source_roster"} | {
            "source_roster": [(r["source_branch"], len(r["source_members"]), r["holds"]) for r in wanted["source_roster"]],
            "source_only": True,
        }
    with tempfile.TemporaryDirectory(prefix="renovo-original-whole-lifecycle-") as directory:
        repo = Path(directory)
        materialized = materialize(repo, source, rows, files)
        equal([materialized["local_base"], materialized["exact_tree"]], [wanted["local_base"], wanted["source_tree"]])
        git(repo, "read-tree", wanted["local_base"])
        initial = root_state(repo)
        stages, by_branch = [], {}
        for c in components:
            receipt = c["receipt"]
            approval = receipt["review_sha256"]
            local = invoke(binary, repo, "branch-" + c["suffix"], c["request"], approval)["local"]
            require(local["created"])
            tree_oid = git(repo, "rev-parse", local["commit"] + "^{tree}").decode().strip()
            equal(tree_oid, c["target"])
            stage = dict(kind=c["kind"], request=c["request"], review_sha256=approval,
                         target_tree=tree_oid, local_commit=local["commit"])
            stages.append(stage)
            by_branch[receipt["source_branch"]] = c | {"stage": stage}
        before = refs(repo)
        request = dict(schema=1, candidate_request=baseline["candidate_request"], components=stages)
        report = invoke(binary, repo, "inspect-original-whole-lifecycle", request)
        for key in ("project", "source_base", "source_tree", "local_base", "baseline_observation_sha256",
                    "baseline_trusted_sha256", "source_flattened_count", "maintenance_source_package_files",
                    "maintenance_lock_owner", "maintenance_lock_owner_count", "quota_usage_scope",
                    "full_source_artifact_complete", "common_live_source_plan", "actual_registry_verified", "remote_stage"):
            equal(report[key], wanted[key])
        for row, expect in zip(report["source_roster"], wanted["source_roster"], strict=True):
            for key in ("source_branch", "source_literal_sequence_complete", "controller_action", "holds"):
                equal(row[key], expect[key])
            for member, prior in zip(row["source_members"], expect["source_members"], strict=True):
                equal({k: member[k] for k in prior}, prior)
            if row["source_branch"] in by_branch:
                c = by_branch[row["source_branch"]]
                receipt, stage = c["receipt"], c["stage"]
                equal(row["local_component"], dict(kind=c["kind"], review_sha256=stage["review_sha256"],
                      source_observation_sha256=receipt["source_observation_sha256"],
                      exact_baseline_observation=receipt["source_observation_sha256"] == wanted["baseline_observation_sha256"],
                      target_tree=stage["target_tree"], local_commit=stage["local_commit"], receipt=receipt))
            else:
                equal(row["local_component"], None)
        equal(report["actual_fixture_refs"], dict(r.split(" ", 1) for r in before))
        lifecycle = report["represented_lifecycle"]
        equal(lifecycle["expected_base"], wanted["local_base"])
        equal(lifecycle["dashboard_update"], None)
        equal(lifecycle["decisions"], [
            dict(group=name, number=None, expected_head=None, action="hold_incomplete",
                 merge_intent=dict(status="disabled_by_trusted_policy" if project == PI else "member_opt_out",
                                   mode="renovo_managed_pr" if project == PI else None))
            for name in sorted(by_branch)
        ])
        compare_maintenance(project, report["maintenance"], wanted, baseline)
        presentation_count, renderings = compare_presentation(binary, repo, request, report)
        equal(refs(repo), before)
        equal(root_state(repo), initial)
        return dict(project=project, exact_source_branches=len(report["source_roster"]),
                    source_members=sum(len(r["source_members"]) for r in report["source_roster"]),
                    presentation_branches_checked=presentation_count, full_pr_body_checked=False,
                    static_bodies_checked=renderings, dynamic_enrichment_checked=False,
                    actual_local_components=len(stages), explicit_unverified_holds=len(report["source_roster"])-len(stages),
                    maintenance_source_proposals=len(report["maintenance_source_package_files"]),
                    maintenance_lock_owner_count=1, actual_refs=len(before),
                    dashboard_unchanged=True, head_index_unchanged=True, actual_registry_verified=False,
                    common_live_source_plan=False, artifact_complete=False, remote_stage=False)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("reference-root", "tree-json", "public-root", "supplied-source-json",
                 "dedupe-reference", "observation-reference"):
        p.add_argument("--" + name, type=Path, required=True)
    p.add_argument("--binary", type=Path)
    a = p.parse_args()
    results = [
        actual(a.reference_root, a.tree_json, a.public_root, a.supplied_source_json,
               a.dedupe_reference, a.observation_reference, project,
               None if a.binary is None else a.binary.resolve())
        for project in (ESLINT, PI)
    ]
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
