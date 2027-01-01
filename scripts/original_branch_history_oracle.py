"""Observe same-title history inputs on the seven fixed original branches.

The generated branch and per-member flags come from unmodified upstream.
No closed PR, platform lookup, publisher or native decision is simulated.
"""
import argparse
import hashlib
import json
from pathlib import Path

from best_practices_oracle import ESLINT, PI, equal
from compare import REVISION, require
from original_branch_presentation_oracle import checked_presentation
from original_complete_tree_candidates_native_oracle import SOURCE_SHA, fixture
from original_complete_tree_source_oracle import (
    SUPPLIED_SOURCE_SHA, TREE_SHA, capture, read_prior,
)

PRESENTATION_SHA = "ad43171a9c377d25d9e88bf414a7aeb8f0755201d6eebb1902c48ad2f30206c6"


def check_flags(item):
    require(item["recreate_when"] in (None, "auto", "always", "never"))
    value = item["recreate_closed"]
    require(value is None or type(value) is bool)


def expected(root, tree, public, supplied):
    observed = capture(root, tree, public, read_prior(supplied),
                       collect_presentation=True, collect_history=True)
    return checked_history(observed)


def checked_history(observed):
    projects = {}
    for project in (ESLINT, PI):
        source = observed["results"][project]
        case, = [c for c in source["branch_witness"] if c["scenario"] == "common_currents"]
        rows = case.pop("source_history")
        for row, branch, view in zip(rows, case["branches"], case["source_presentation"], strict=True):
            equal(row["source_branch"], branch["name"])
            equal(row["pr_title"], view["pr_title"])
            check_flags(row)
            for key in ("base_branch", "branch_prefix", "branch_prefix_old"):
                require(row[key] is None or isinstance(row[key], str))
            for item, member in zip(row["members"], branch["members"], strict=True):
                # Maintain source occurrence order, including repeated pins
                # and the two nameless maintenance entries in the Pi tree.
                equal(item.pop("identity"), member)
                check_flags(item)
        projects[project] = dict(commit=source["commit"], tree=source["tree"], branches=rows)

    # Also checks all six prior source scenarios, not just the new rows.
    equal(checked_presentation(observed), fixture("branch-presentation.reference.json", PRESENTATION_SHA))
    return dict(schema=1, revision=REVISION, tree_fixture_sha256=TREE_SHA,
                supplied_source_fixture_sha256=SUPPLIED_SOURCE_SHA,
                branch_witness_sha256=SOURCE_SHA, presentation_sha256=PRESENTATION_SHA,
                scenario="common_currents", synthetic_release_catalog=True,
                platform_history_checked=False, remote_stage=False, projects=projects)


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
    rows = [b for project in result["projects"].values() for b in project["branches"]]
    print(json.dumps(dict(sha256=hashlib.sha256(raw).hexdigest(), branches=len(rows),
                          members=sum(len(b["members"]) for b in rows),
                          platform_history_checked=False, remote_stage=False)))


if __name__ == "__main__":
    main()
