"""Produce the Rust joint fixture from the pinned, original seven-file source.

Input: the json.dumps(shared).encode() stream already verified by
original_joint_npm_native_oracle.py before full-tree replay. This converter
only reads files. It never runs Renovo, a package manager or a source probe.
"""
import argparse
import hashlib
import json
from pathlib import Path

from original_complete_tree_source_oracle import SUPPLIED_SOURCE_SHA, read_prior
from original_joint_source_native_oracle import payload

ROOT = Path(__file__).resolve().parents[1]
FIXED = ROOT / "tests/support/original_complete_tree_cases.json"
FIXED_SHA = "4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9"


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def canonical(value):
    return json.dumps(value, separators=(",", ":"), sort_keys=True, ensure_ascii=False).encode()


def check(condition):
    if not condition:
        raise ValueError("unexpected original joint source shape or identity")


def sample(q, snapshot, candidate):
    """Keep source order for requests, candidates, branch members and drops."""
    basis = snapshot["profile"]["basis"]
    workflow = snapshot["workflow"]
    workflow_id = workflow["sha256"] if workflow else None
    check(q["workflow"] == workflow)
    check(q["trusted"] == {
        "policy": snapshot["trusted"]["policy"],
        "workflow_sha256": workflow_id,
        "max_response_age_seconds": snapshot["trusted"]["max_response_age_seconds"],
    })
    rows = q["observed"]["responses"]
    check(q["observed"] == {
        "basis": basis, "workflow_sha256": workflow_id, "origin": "synthetic_finite",
        "now": candidate["now"], "responses": rows,
    })

    # Commit digests of the complete ordered lists, not just their sizes.
    # Each final member has fewer fields than its pre-grouping candidate.
    joint = candidate["joint"]
    flat = joint["flat"]
    branches = joint["branches"]
    columns = list(branches[0]["members"][0])
    check(all(set(m) == set(columns) for b in branches for m in b["members"]))
    drops = candidate["source_branch_membership_drops"]
    members = sum(len(b["members"]) for b in branches)
    check(members + len(drops) == len(flat))
    return {
        "scenario": candidate["scenario"], "now": candidate["now"], "responses": rows,
        "input_sha256": digest(canonical(q)),
        "counts": [len(flat), len(branches), members, len(drops)],
        "flattened_sha256": digest(canonical(flat)),
        "member_fields": columns,
        "branches_sha256": digest(canonical(branches)),
        "drops": drops,
    }


def convert(source):
    fixed_bytes = FIXED.read_bytes()
    check(digest(fixed_bytes) == FIXED_SHA)
    fixed = json.loads(fixed_bytes)
    result = {}
    for name, observation in source["results"].items():
        snapshot = fixed["projects"][name]
        profile = snapshot["profile"]
        files = {
            "renovate.json5": profile["config"],
            "package.json": profile["manifest"],
            profile["basis"]["lock_path"]: profile["lock"],
        }
        if snapshot["workflow"]:
            workflow = snapshot["workflow"]
            files[workflow["path"]] = workflow["contents"]

        # Reuse only the exact supplied profile. The complete trees have
        # different file sets, release observations and update candidates.
        cases = []
        for report in observation["reports"]:
            q = payload(name, files, observation, fixed["recommended_groups"], report)
            check(q["profile"] == dict(profile, recommended_groups=fixed["recommended_groups"]))
            cases.append(sample(q, snapshot, report))
        check(len(cases) == 5)
        result[name] = {"inventory": observation["inventory"], "cases": cases}

    check(set(result) == set(fixed["projects"]))
    return {
        "supplied_source_sha256": SUPPLIED_SOURCE_SHA, "fixed_sha256": FIXED_SHA,
        "revision": source["revision"], "projects": result,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("captured_source", type=Path)
    args = parser.parse_args()
    print(canonical(convert(read_prior(args.captured_source))).decode())
