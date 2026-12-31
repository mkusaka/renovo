"""Freeze only the two independently evaluated positive supplementary receipts.

The original seven-case request fixture remains unchanged. Reconstruct the
same source-bound requests from it, then compare to both existing independent
source/graph oracles before preserving the small additional expectations.
No native, registry, package, workflow, or Git execution.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path
from best_practices_oracle import ESLINT, equal
from original_complete_tree_full_fixture import checked
from original_complete_tree_source_oracle import read_prior
from original_eslint_mixed_tree_pin_lifecycle_oracle import (
    ACTION_COMMIT, ACTION_REF, SYNTHETIC_COMMIT, expected as mixed_expected,
    expected_tree, payload_for,
)
from original_eslint_historical_range_oracle import expected as historical_expected

ORIGINAL_SHA = "4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9"


def frozen_candidate(frozen, case_name, source_base):
    source = frozen["projects"][ESLINT]
    case, = [c for c in source["cases"] if c["name"] == case_name]
    profile = copy.deepcopy(source["profile"])
    profile["recommended_groups"] = frozen["recommended_groups"]
    q = dict(schema=1, extraction=dict(schema=1, profile=profile, workflow=source["workflow"],
              project=ESLINT, tree_fixture=frozen["tree_fixture"]),
             observed=copy.deepcopy(case["observed"]), trusted=copy.deepcopy(source["trusted"]))
    for basis in (q["extraction"]["profile"]["basis"], q["observed"]["basis"],
                  q["trusted"]["policy"]["basis"]):
        basis["base"] = source_base
    equal(q["extraction"]["workflow"], None)
    return q


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("reference-root", "tree-json", "public-root", "supplied-source-json",
                 "dedupe-reference", "observation-reference", "archive-reference",
                 "frozen", "output"):
        p.add_argument("--" + name, required=True, type=Path)
    a = p.parse_args()
    original = a.frozen.read_bytes()
    equal(hashlib.sha256(original).hexdigest(), ORIGINAL_SHA)
    frozen = json.loads(original)
    source, rows, files = checked(a.tree_json, a.public_root)[ESLINT]
    mixed = payload_for(files, a.reference_root, a.tree_json, read_prior(a.supplied_source_json))
    receipt, changed = mixed_expected(files, mixed, a.dedupe_reference, a.observation_reference)
    reconstructed = frozen_candidate(frozen, "common_currents", source["commit"])
    response, = [r for r in reconstructed["observed"]["responses"]
                 if r["key"] == {"datasource": "github-tags", "package_name": "actions/checkout"}]
    release, = response["response"]["response"]["raw_releases"]
    equal([release["tag"], release["digest"]], [ACTION_REF, SYNTHETIC_COMMIT])
    release["digest"] = ACTION_COMMIT
    equal(reconstructed, mixed["candidate_request"])
    historical, historical_receipt = historical_expected(
        a.reference_root, a.tree_json, a.public_root, a.supplied_source_json, a.archive_reference)
    equal(frozen_candidate(frozen, "historical_compare_versions_6_1_0", source["commit"]),
          historical["candidate_request"])
    supplement = dict(schema=1, original_fixture_sha256=ORIGINAL_SHA,
                      mixed=dict(receipt=receipt, target_tree=expected_tree(rows, changed),
                                 synthetic_action_digest=SYNTHETIC_COMMIT),
                      historical=dict(receipt=historical_receipt))
    raw = (json.dumps(supplement, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n").encode()
    a.output.write_bytes(raw)
    print(json.dumps(dict(bytes=len(raw), sha256=hashlib.sha256(raw).hexdigest(),
                          independent_request_comparisons=2), indent=2))


if __name__ == "__main__":
    main()
