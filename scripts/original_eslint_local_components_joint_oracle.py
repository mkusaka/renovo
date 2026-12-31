"""Ordinary coexistence of three independently reviewed original ESLint snapshots.

One inert exact original source tree, three previously verified scoped
candidate reviews, positive creation/retry/stage and one withdrawal/restore
without changing the other branches or HEAD/index. They have distinct checked
source observations: this is not one common live Renovate plan, a full worker
or source-repository/remote/provider operation.
"""
import argparse
import json
from pathlib import Path
import tempfile
from best_practices_oracle import ESLINT, equal
from original_complete_tree_full_fixture import checked, git, materialize
from original_complete_tree_source_oracle import read_prior
from original_eslint_tree_pin_lifecycle_oracle import (
    LOCAL_BASE, SOURCE_TREE, expected as typed_expected, expected_tree,
    payload_for as typed_payload,
)
from original_eslint_mixed_tree_pin_lifecycle_oracle import (
    expected as mixed_expected, payload_for as mixed_payload,
)
from original_eslint_historical_tree_range_oracle import expected as historical_expected
from original_tree_pin_lifecycle_oracle import invoke, refs, root_state, roster

EXPECTED = {
    "definitelytyped": ("d5a14a6868e2f437dbeb553653a452f32ed78c352aee9594935311294d825858", "222c5f5f3962a46bd00abc840a14f315b64dce4e"),
    "mixed": ("b40c729ea0d01f3d7feb11dd5eb085d2ac9345c446906888b9ddd7c62fcb1dc2", "a25bf1da7e31688024684ee5331b2dfb7d2260ff"),
    "historical": ("457d2c68106e8bd9671461ec8dd8ebb2be359087fad3ff990e690e940d6ac5ef", "28beb0f423e870c7cb6390195ae0d390c640da4f"),
}


def expected(root, tree, public, supplied, dedupe, observation, archive):
    source, rows, files = checked(tree, public)[ESLINT]
    prior = read_prior(supplied)
    typed_request = typed_payload(files, root, tree, prior, "common_currents")
    typed_receipt, typed_pair = typed_expected(files, typed_request, dedupe)
    mixed_request = mixed_payload(files, root, tree, prior)
    mixed_receipt, mixed_pair = mixed_expected(files, mixed_request, dedupe, observation)
    hs, hr, hf, historical_pair, historical_request, historical_receipt = historical_expected(
        root, tree, public, supplied, archive)
    equal([hs, hr, hf], [source, rows, files])
    scopes = {
        "definitelytyped": dict(suffix="original-eslint-tree-pins", request=typed_request,
                               receipt=typed_receipt, changes=typed_pair),
        "mixed": dict(suffix="original-eslint-mixed-tree-pins", request=mixed_request,
                      receipt=mixed_receipt, changes=mixed_pair),
        "historical": dict(suffix="original-eslint-historical-tree-range", request=historical_request,
                           receipt=historical_receipt, changes=historical_pair),
    }
    observations = set()
    for name, scope in scopes.items():
        receipt = scope["receipt"]
        target = expected_tree(rows, scope["changes"])
        equal([receipt["review_sha256"], target], list(EXPECTED[name]))
        equal([receipt["local_base"], receipt["source_tree"]], [LOCAL_BASE, SOURCE_TREE])
        equal([receipt["whole_artifact_complete"], receipt["remote_stage"]], [False, False])
        source_receipt = receipt["component"] if name == "historical" else receipt
        observation_sha = source_receipt["source_observation_sha256"]
        observations.add(observation_sha)
        scope["target"] = target
        scope["observation"] = observation_sha
    equal(len(observations), len(scopes))
    return source, rows, files, scopes


def actual(root, tree, public, supplied, dedupe, observation, archive, binary, lifecycle_intents=False):
    source, rows, files, scopes = expected(root, tree, public, supplied, dedupe, observation, archive)
    report = dict(source_tree=SOURCE_TREE, local_base=LOCAL_BASE,
                  observations_distinct=True, common_live_source_plan=False,
                  scopes={name: dict(source_branch=s["receipt"]["source_branch"],
                                    observation_sha256=s["observation"],
                                    review_sha256=s["receipt"]["review_sha256"],
                                    candidate_tree=s["target"], changed_paths=sorted(s["changes"]))
                          for name, s in scopes.items()},
                  source_post_update_complete=False, runtime_verified=False,
                  whole_artifact_complete=False, remote_stage=False)
    if lifecycle_intents:
        from original_eslint_lifecycle_operations import source_expectations
        report["lifecycle_source_expectations"] = source_expectations(scopes)
    if binary is None:
        return dict(report, source_only=True, native_executed=False)
    with tempfile.TemporaryDirectory(prefix="renovo-original-eslint-coexistence-") as directory:
        repo = Path(directory)
        info = materialize(repo, source, rows, files)
        equal([info["local_base"], info["exact_tree"]], [LOCAL_BASE, SOURCE_TREE])
        git(repo, "read-tree", LOCAL_BASE)
        initial = root_state(repo)
        initial_refs = refs(repo)
        original = roster(repo, LOCAL_BASE)

        def run(name, mode, *args):
            scope = scopes[name]
            return invoke(binary, repo, mode + "-" + scope["suffix"], scope["request"], *args)

        def scope_args(name):
            scope = scopes[name]
            return [scope["receipt"]["review_sha256"], scope["target"], scope["commit"]]

        for name, scope in scopes.items():
            receipt = scope["receipt"]
            target = scope["target"]
            equal(run(name, "verify"), receipt)
            result = run(name, "branch", receipt["review_sha256"])
            local = result["local"]
            scope["commit"] = local["commit"]
            scope["branch"] = "refs/heads/" + local["branch"]
            equal(local, dict(branch="renovo/" + LOCAL_BASE + "/" + target,
                              commit=scope["commit"], created=True))
            equal(git(repo, "show", "--no-patch", "--format=%T %P", scope["commit"]).decode().strip(),
                  target + " " + LOCAL_BASE)
            candidate = roster(repo, scope["commit"])
            equal(sorted(candidate), sorted(original))
            equal(sorted(k for k in candidate if candidate[k] != original[k]), sorted(scope["changes"]))
            for path, contents in scope["changes"].items():
                equal(git(repo, "show", scope["commit"] + ":" + path).decode(), contents)
            equal(root_state(repo), initial)
            report["scopes"][name]["commit"] = scope["commit"]

        expected_live = sorted(initial_refs + [s["branch"] + " " + s["commit"] for s in scopes.values()])
        equal(sorted(refs(repo)), expected_live)
        equal(len({s["commit"] for s in scopes.values()}), 3)
        for name, scope in scopes.items():
            args = scope_args(name)
            stage = run(name, "stage-check", *args)
            equal([stage["files"], stage["reviewed_only"], stage["remote_stage"], stage["commit"], stage["tree"]],
                  [len(scope["changes"]), True, False, scope["commit"], scope["target"]])
            scope["stage"] = stage
            if lifecycle_intents:
                from original_eslint_lifecycle_operations import observe
                report.setdefault("lifecycle_intents", {})[name] = observe(binary, repo, name, scope)
            repeat = run(name, "branch", args[0])
            equal(repeat["local"], dict(branch=scope["branch"].removeprefix("refs/heads/"),
                                       commit=scope["commit"], created=False))
        equal(sorted(refs(repo)), expected_live)

        # One ordinary maintenance operation on the historical candidate,
        # while the already-reviewed other two candidates stay live.
        name = "historical"
        historical = scopes[name]
        args = scope_args(name)
        withdrawn = run(name, "withdraw", *args)
        equal([withdrawn["withdrawn"], withdrawn["restored"], withdrawn["commit"]],
              [True, False, historical["commit"]])
        recovery = "refs/renovo/recovery/" + LOCAL_BASE + "/" + historical["target"] + " " + historical["commit"]
        expected_withdrawn = sorted([r for r in expected_live if r != historical["branch"] + " " + historical["commit"]] + [recovery])
        equal(sorted(refs(repo)), expected_withdrawn)
        for other in ("definitelytyped", "mixed"):
            equal(run(other, "stage-check", *scope_args(other)), scopes[other]["stage"])
        equal(root_state(repo), initial)
        restored = run(name, "restore", *args)
        equal([restored["withdrawn"], restored["restored"], restored["commit"]],
              [False, True, historical["commit"]])
        equal(sorted(refs(repo)), expected_live)
        for other, scope in scopes.items():
            equal(run(other, "stage-check", *scope_args(other)), scope["stage"])
        equal(root_state(repo), initial)
        return dict(report, source_only=False, native_executed=True,
                    branches_coexisting=3, idempotent_retries=3, stage_checks=8,
                    historical_withdraw_restore=1, independent_other_branches_unchanged=True,
                    head_index_unchanged=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("reference-root", "tree-json", "public-root", "supplied-source-json",
                 "dedupe-reference", "observation-reference", "archive-reference"):
        p.add_argument("--" + name, required=True, type=Path)
    p.add_argument("--binary", type=Path)
    p.add_argument("--lifecycle-intents", action="store_true")
    a = p.parse_args()
    print(json.dumps(actual(a.reference_root, a.tree_json, a.public_root, a.supplied_source_json,
                            a.dedupe_reference, a.observation_reference, a.archive_reference,
                            None if a.binary is None else a.binary.resolve(), a.lifecycle_intents), indent=2))


if __name__ == "__main__":
    main()
