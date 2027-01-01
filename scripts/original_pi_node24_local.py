"""Verify only the original Pi Node 24 file lifecycle on an inert Git tree.

--freeze uses only existing source fixtures. --binary checks all source
branches before exercising the selected file on a disposable private index.
No project checkout, package worker, interpreter install, registry or PR.
"""
import argparse
from copy import deepcopy
import json
from pathlib import Path
import tempfile

from best_practices_oracle import PI, equal
from compare import require
from freeze_original_complete_tree_cargo import expected_case
from original_complete_tree_full_fixture import checked, git, materialize
from original_pi_node24_native import facts, inputs, native
from original_pi_node24_source import BRANCH, PATH, TARGET, single
from original_tree_pin_lifecycle_oracle import (
    LOCAL_BASE, SOURCE_BASE, SOURCE_TREE, compact_hash, invoke, refs, root_state, roster,
)


def expected(source, local, rows, files):
    fixed = facts(source, local, rows, files)
    # Native policy holds are not in the upstream planner. Keep this
    # independent mapping next to the source-derived order and literal bytes.
    held = {
        "renovate/github-actions-non-major-updates": [
            "held_registry_digest_and_runtime_unverified", "held_source_literal_edit_failed"],
        BRANCH: ["held_node_runtime_unverified"],
        "renovate/pin-dependencies": ["held_verified_lock_or_runtime_receipt_missing"],
        "renovate/lock-file-maintenance": ["held_lock_worker_not_invoked"],
        "renovate/jdx-jactionlint-replacement": ["held_regex_renamed_directive_but_old_tool_commands"],
    }
    branches = []
    for b, w in zip(source["branches"], source["source_literal_artifact_witness"], strict=True):
        equal(b["name"], w["branch"])
        branches.append(dict(
            branch=b["name"], members=len(b["members"]),
            literal_complete=w["source_literal_sequence_complete"],
            changed_paths=[e["path"] for e in w["changed_files"]],
            operational_holds=held.pop(b["name"]),
        ))
    require(not held)
    fields = [
        "renovo-original-pi-nodenv-v1", SOURCE_BASE, SOURCE_TREE, LOCAL_BASE,
        fixed["target_tree"], BRANCH, PATH, fixed["old_value"], fixed["new_value"],
        fixed["engine_resolution"], fixed["old_file_sha256"], fixed["new_file_sha256"],
        fixed["source_observation_sha256"], fixed["source_trusted_sha256"],
        fixed["source_witness_sha256"], fixed["catalog_sha256"], fixed["archive_sha256"],
        "runtime-and-remote-unverified",
    ]
    return dict(schema=1, **fixed, source_roster=branches,
                review_sha256=compact_hash([fields, branches]), local_file_reviewed=True,
                synthetic_release_catalog=True, exact_release_time_verified=False,
                actual_registry_verified=False, runtime_verified=False,
                whole_artifact_complete=False, remote_stage=False)


def freeze(source, local, rows, files):
    responses = local["candidate_request"]["observed"]["responses"]
    key = dict(datasource="node-version", package_name="node")
    return dict(node=single(responses, "key", key), expected=expected_case(source),
                receipt=expected(source, local, rows, files))


def actual(root, tree, public, prior, binary):
    result = native(root, tree, public, prior, binary)
    witness, request, rows, files = inputs(root, tree, public, prior)
    wanted = expected(witness, request, rows, files)
    equal(result["source_roster"], wanted["source_roster"])
    parent, _, _ = checked(tree, public)[PI]
    target = wanted["target_tree"]
    digest = wanted["review_sha256"]
    with tempfile.TemporaryDirectory(prefix="renovo-pi-node24-") as directory:
        repo = Path(directory)
        info = materialize(repo, parent, rows, files)
        equal(info["local_base"], LOCAL_BASE)
        git(repo, "read-tree", LOCAL_BASE)
        initial = root_state(repo)
        equal(initial[:2], [LOCAL_BASE, SOURCE_TREE])
        equal(initial[-1], [])
        before = roster(repo, LOCAL_BASE)
        equal(len(before), 20)
        main = "refs/heads/main " + LOCAL_BASE
        equal(refs(repo), [main])

        def run(action, *args):
            return invoke(binary, repo, action + "-original-pi-node24", request, *args)

        equal(run("verify"), wanted)
        equal(refs(repo), [main])
        first = run("branch", digest)
        commit = first["local"]["commit"]
        ref = f"refs/heads/renovo/{LOCAL_BASE}/{target}"
        recovery = f"refs/renovo/recovery/{LOCAL_BASE}/{target}"
        live = sorted([main, f"{ref} {commit}"])
        header = dict(source_branch=BRANCH, review_sha256=digest, runtime_verified=False,
                      remote_stage=False)
        equal(first, dict(**header, whole_artifact_complete=False,
                          local=dict(branch=ref.removeprefix("refs/heads/"),
                                     created=True, commit=commit)))
        equal(refs(repo), live)
        equal(git(repo, "show", "--no-patch", "--format=%T %P", commit).decode().strip(),
              f"{target} {LOCAL_BASE}")
        after = roster(repo, commit)
        require(before.keys() == after.keys())
        equal([p for p in before if before[p] != after[p]], [PATH])
        equal(git(repo, "show", commit + ":" + PATH).decode(), TARGET + "\n")
        equal(root_state(repo), initial)
        stage = dict(**header, local_base=LOCAL_BASE, files=1, tree=target,
                     commit=commit, reviewed_only=True)
        equal(run("stage-check", digest, target, commit), stage)
        retry = deepcopy(first)
        retry["local"]["created"] = False
        equal(run("branch", digest), retry)
        equal(refs(repo), live)
        move = dict(**header, tree=target, commit=commit)
        equal(run("withdraw", digest, target, commit), dict(**move, withdrawn=True, restored=False))
        equal(refs(repo), sorted([main, f"{recovery} {commit}"]))
        equal(root_state(repo), initial)
        equal(run("restore", digest, target, commit), dict(**move, withdrawn=False, restored=True))
        equal(run("stage-check", digest, target, commit), stage)
        equal(refs(repo), live)
        equal(root_state(repo), initial)
    result.update(
        local_lifecycle_checked=True, review_sha256=digest, changed_paths=[PATH],
        unchanged_blobs=19, create=1, idempotent_retry=1, withdraw_restore=1, stage_checks=2,
        head_index_worktree_unchanged=True, exact_release_time_verified=False,
    )
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("reference-root", "tree-json", "public-root", "supplied-source-json"):
        parser.add_argument("--" + name, required=True, type=Path)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--freeze", type=Path)
    mode.add_argument("--binary", type=Path)
    a = parser.parse_args()
    args = (a.reference_root, a.tree_json, a.public_root, a.supplied_source_json)
    if a.freeze:
        frozen = freeze(*inputs(*args))
        raw = (json.dumps(frozen, ensure_ascii=False, sort_keys=True, indent=2) + "\n").encode()
        with a.freeze.open("xb") as f:
            f.write(raw)
    else:
        print(json.dumps(actual(*args, a.binary.resolve()), indent=2))


if __name__ == "__main__":
    main()
