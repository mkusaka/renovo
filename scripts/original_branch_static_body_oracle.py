"""Render static local and GitHub bodies on the original seven source branches.

No remote operations, live changelogs, existing PR context, or project
execution. A static branch template is not the final text on a platform.
"""
import argparse
import base64
import hashlib
import json
from pathlib import Path

from best_practices_oracle import ESLINT, PI, equal
from compare import REVISION, require
from original_branch_history_oracle import PRESENTATION_SHA, checked_history
from original_complete_tree_candidates_native_oracle import SOURCE_SHA, fixture
from original_complete_tree_source_oracle import (
    SUPPLIED_SOURCE_SHA, TREE_SHA, capture, read_prior,
)

HISTORY_SHA = "8531bd832678600292d5b36b7e440979406d90b0b50a144294997926dfc0d5ac"


def encode(result):
    return (json.dumps(result, ensure_ascii=False, indent=2, sort_keys=True) + "\n").encode()


def check_row(row, history, presentation, branch):
    equal(row["source_branch"], branch["name"])
    equal(row["pr_title"], presentation["pr_title"])
    equal(row["base_branch"], history["base_branch"])
    equal(row["settings"]["recreate_closed"], history["recreate_closed"])
    equal(row["settings"]["automerge"], branch["auto"])
    equal(row["member_count"], len(branch["members"]))
    equal(row["debug_data"]["targetBranch"], history["base_branch"])
    equal(row["debug_data"]["labels"], [])
    for member in branch["members"]:
        # No version change eligible for a changelog lookup in this fixed
        # catalog. We do not call an enrichment worker to obtain live notes.
        before, after = member["current_version"], member["release"]
        require(not before or not after or before == after)
    debug = json.dumps(row["debug_data"], sort_keys=True, separators=(",", ":")).encode()
    marker = "<!--renovate-debug:" + base64.b64encode(debug).decode() + "-->\n"
    local, github = row["local_body"], row["github_body"]
    require(local.startswith(presentation["pr_updates_table"].strip() + "\n"))
    for body in (local, github):
        require(body.endswith(marker) and "### Configuration" in body)
        require("<!-- rebase-check -->" in body and "### Release Notes" not in body)
        require(len(body.encode("utf-16-le")) // 2 < 25000)


def expected(root, tree, public, supplied):
    observed = capture(root, tree, public, read_prior(supplied), collect_presentation=True,
                       collect_history=True, collect_static_body=True)
    projects = {}
    for project in (ESLINT, PI):
        source = observed["results"][project]
        case, = [c for c in source["branch_witness"] if c["scenario"] == "common_currents"]
        rows = case.pop("source_static_body")
        for row in zip(rows, case["source_history"], case["source_presentation"],
                       case["branches"], strict=True):
            check_row(*row)
        projects[project] = dict(commit=source["commit"], tree=source["tree"], branches=rows)

    # Preserve the previous identity, titles, history flags and every ordered
    # presentation member as well as all six repository/scenario witnesses.
    equal(checked_history(observed), fixture("branch-history.reference.json", HISTORY_SHA))
    return dict(schema=1, revision=REVISION, tree_fixture_sha256=TREE_SHA,
                supplied_source_fixture_sha256=SUPPLIED_SOURCE_SHA,
                branch_witness_sha256=SOURCE_SHA, presentation_sha256=PRESENTATION_SHA,
                history_sha256=HISTORY_SHA, scenario="common_currents",
                synthetic_release_catalog=True, static_template_only=True,
                dynamic_enrichment_checked=False, full_pr_body_checked=False,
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
    raw = encode(result)
    if args.verify:
        require(args.verify.read_bytes() == raw)
    else:
        with args.output.open("xb") as f:
            f.write(raw)
    rows = [b for project in result["projects"].values() for b in project["branches"]]
    print(json.dumps(dict(sha256=hashlib.sha256(raw).hexdigest(), branches=len(rows),
                          members=sum(b["member_count"] for b in rows),
                          static_bodies=2 * len(rows), full_pr_body_checked=False,
                          remote_stage=False)))


if __name__ == "__main__":
    main()
