"""Independent fixed historical ordinary two-file local fixture component.

Read existing frozen source and archive receipts only. The default source-only
mode calculates the prospective complete Git object/approval independently.
An optional native binary exercises only ordinary disposable local Git paths,
never the source checkout, packages, worker, workflow or a remote.
"""
import argparse
import json
from pathlib import Path
import tempfile
from best_practices_oracle import ESLINT, equal
from original_complete_tree_full_fixture import checked, git, materialize
from original_eslint_historical_range_oracle import expected as component_expected
from original_eslint_tree_pin_lifecycle_oracle import (
    LOCAL_BASE, SOURCE_TREE, expected_tree,
)
from original_tree_pin_lifecycle_oracle import (
    digest_fields, invoke, refs, root_state, roster, sha,
)
from public_history_npm import MAJORS
from public_yarn_graph import proposal

TARGET = "28beb0f423e870c7cb6390195ae0d390c640da4f"
REVIEW = "457d2c68106e8bd9671461ec8dd8ebb2be359087fad3ff990e690e940d6ac5ef"
SUFFIX = "original-eslint-historical-tree-range"


def expected(root, tree, public, prior, archive):
    source, rows, files = checked(tree, public)[ESLINT]
    request, component = component_expected(root, tree, public, prior, archive)
    manifest, lock = proposal(files, next(row for row in MAJORS if row[0] == 35))
    changed = {"package.json": manifest, "yarn.lock": lock}
    equal([sha(manifest), sha(lock)], [component["candidate_manifest_sha256"], component["candidate_lock_sha256"]])
    equal(expected_tree(rows, changed), TARGET)
    review = digest_fields([
        "renovo-original-eslint-historical-local-tree-v1", LOCAL_BASE,
        SOURCE_TREE, TARGET, component["component_sha256"], "two-root-paths",
        "source-post-update-not-executed", "artifact-runtime-remote-incomplete",
    ])
    equal(review, REVIEW)
    wanted = dict(schema=1, source_branch=component["source_branch"], local_base=LOCAL_BASE,
                  source_tree=SOURCE_TREE, target_tree=TARGET, component=component,
                  review_sha256=review, local_tree_component_complete=True,
                  source_post_update_complete=False, runtime_verified=False,
                  whole_artifact_complete=False, remote_stage=False)
    return source, rows, files, changed, dict(schema=1, component_request=request,
                                              local_base=LOCAL_BASE, source_tree=SOURCE_TREE), wanted


def actual(root, tree, public, prior, archive, binary):
    source, rows, files, changed, request, wanted = expected(root, tree, public, prior, archive)
    if binary is None:
        return dict(review_sha256=REVIEW, target_tree=TARGET,
                    component_sha256=wanted["component"]["component_sha256"],
                    source_only=True, native_executed=False)
    with tempfile.TemporaryDirectory(prefix="renovo-original-eslint-history-range-") as directory:
        repo = Path(directory)
        info = materialize(repo, source, rows, files)
        equal([info["local_base"], info["exact_tree"]], [LOCAL_BASE, SOURCE_TREE])
        git(repo, "read-tree", LOCAL_BASE)
        initial = root_state(repo)
        original = roster(repo, LOCAL_BASE)
        def run(mode, *args):
            return invoke(binary, repo, mode + "-" + SUFFIX, request, *args)
        equal(run("verify"), wanted)
        branch = run("branch", REVIEW)
        local = branch["local"]
        commit = local["commit"]
        equal(local, dict(branch="renovo/" + LOCAL_BASE + "/" + TARGET, commit=commit, created=True))
        equal(git(repo, "show", "--no-patch", "--format=%T %P", commit).decode().strip(),
              TARGET + " " + LOCAL_BASE)
        candidate = roster(repo, commit)
        equal(sorted(candidate), sorted(original))
        equal(sorted(k for k in candidate if candidate[k] != original[k]), sorted(changed))
        for path, contents in changed.items():
            equal(git(repo, "show", commit + ":" + path).decode(), contents)
        for path in ("examples/package.json", "examples/yarn.lock", "renovate.json5", ".github/workflows/build.yml"):
            equal(git(repo, "show", commit + ":" + path).decode(), files[path])
        stage = dict(source_branch=wanted["source_branch"], files=2, local_base=LOCAL_BASE,
                     tree=TARGET, commit=commit, review_sha256=REVIEW, reviewed_only=True,
                     source_post_update_complete=False, runtime_verified=False,
                     whole_artifact_complete=False, remote_stage=False)
        equal(run("stage-check", REVIEW, TARGET, commit), stage)
        retry = run("branch", REVIEW)
        equal(retry["local"], dict(branch=local["branch"], commit=commit, created=False))
        live = refs(repo)
        equal(root_state(repo), initial)
        withdrawn = run("withdraw", REVIEW, TARGET, commit)
        equal([withdrawn["withdrawn"], withdrawn["restored"], withdrawn["commit"]], [True, False, commit])
        restored = run("restore", REVIEW, TARGET, commit)
        equal([restored["withdrawn"], restored["restored"], restored["commit"]], [False, True, commit])
        equal(refs(repo), live)
        equal(run("stage-check", REVIEW, TARGET, commit), stage)
        equal(root_state(repo), initial)
        return dict(review_sha256=REVIEW, target_tree=TARGET,
                    component_sha256=wanted["component"]["component_sha256"],
                    changed_paths=sorted(changed), unchanged_paths=18, create=1,
                    idempotent_retry=1, stage_checks=2, withdraw_restore=1, head_index_unchanged=True,
                    source_post_update_complete=False, runtime_verified=False,
                    whole_artifact_complete=False, remote_stage=False)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("reference-root", "tree-json", "public-root", "supplied-source-json", "archive-reference"):
        p.add_argument("--" + name, type=Path, required=True)
    p.add_argument("--binary", type=Path)
    a = p.parse_args()
    print(json.dumps(actual(a.reference_root, a.tree_json, a.public_root, a.supplied_source_json,
                            a.archive_reference, None if a.binary is None else a.binary.resolve()), indent=2))


if __name__ == "__main__":
    main()
