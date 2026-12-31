"""Capture fixed original branch commit messages and PR update tables.

Only the already pinned public-source roster and finite release responses
are admitted. Final PR body assembly and platform publication are out of
scope. Nothing provided by this script is accepted by the native controller.
"""
import argparse
import hashlib
import json
from pathlib import Path

from best_practices_oracle import ESLINT, PI, equal
from compare import REVISION, require
from original_complete_tree_candidates_native_oracle import SOURCE_SHA, fixture
from original_complete_tree_source_oracle import (
    SUPPLIED_SOURCE_SHA, TREE_SHA, capture, read_prior,
)


def expected(root, tree, public, supplied):
    observed = capture(root, tree, public, read_prior(supplied), collect_presentation=True)
    return checked_presentation(observed)


def checked_presentation(observed):
    saved = fixture("branch-witness.reference.json", SOURCE_SHA)
    projects = {}
    for project, branch_count, member_count in [(ESLINT, 3, 13), (PI, 4, 7)]:
        source = observed["results"][project]
        case, = [c for c in source["branch_witness"] if c["scenario"] == "common_currents"]
        presentations = case.pop("source_presentation")
        equal(len(presentations), branch_count)
        equal(sum(len(p["members"]) for p in presentations), member_count)
        for presentation, branch in zip(presentations, case["branches"], strict=True):
            equal(presentation["source_branch"], branch["name"])
            for item, member in zip(presentation["members"], branch["members"], strict=True):
                # Preserve association with every original occurrence. Neither
                # sort nor key by depName: maintenance has no depName.
                equal(item.pop("identity"), member)
            message = presentation["commit_message"]
            title, marker, suffix = message.partition("\n\n")
            equal(title, presentation["pr_title"])
            require(not marker or suffix.startswith("| datasource |"))
            presentation["commit_body_table"] = suffix if marker else None
        projects[project] = dict(commit=source["commit"], tree=source["tree"],
                                 branches=presentations)
    # Removing only the new observation must reproduce all prior extraction,
    # lookup and branch records (both repositories, all three scenarios).
    equal(observed, saved)
    return dict(schema=1, revision=REVISION, tree_fixture_sha256=TREE_SHA,
                supplied_source_fixture_sha256=SUPPLIED_SOURCE_SHA,
                branch_witness_sha256=SOURCE_SHA, scenario="common_currents",
                synthetic_release_catalog=True, full_pr_body_checked=False,
                remote_stage=False, projects=projects)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("reference-root", "tree-json", "public-root", "supplied-source-json"):
        parser.add_argument("--" + name, type=Path, required=True)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--output", type=Path)
    mode.add_argument("--verify", type=Path)
    args = parser.parse_args()
    result = expected(args.reference_root.resolve(), args.tree_json.resolve(),
                      args.public_root.resolve(), args.supplied_source_json.resolve())
    raw = (json.dumps(result, ensure_ascii=False, indent=2, sort_keys=True) + "\n").encode()
    if args.verify:
        require(args.verify.read_bytes() == raw)
    else:
        with args.output.open("xb") as f:
            f.write(raw)
    print(json.dumps(dict(sha256=hashlib.sha256(raw).hexdigest(), branches=7,
                          members=20, full_pr_body_checked=False, remote_stage=False)))


if __name__ == "__main__":
    main()
