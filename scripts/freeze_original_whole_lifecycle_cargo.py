"""Freeze tiny independent exact roster expectations for two ordinary tests.

Reuse the existing seven-case raw source and supplemental typed receipts.
No registry, source runtime, native binary or Git operation.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path
from best_practices_oracle import ESLINT, PI, equal
from freeze_original_complete_tree_cargo import canonical_hash
from original_whole_lifecycle_oracle import expectations

RAW_SHA = "4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9"
EXTRA_SHA = "6f047a600f50780300b9a153d46cb590a18ed38d513f083a81092e1ca495c751"


def checked_json(path, digest):
    raw = path.read_bytes()
    equal(hashlib.sha256(raw).hexdigest(), digest)
    return json.loads(raw)


def candidate(frozen, project, base):
    s = frozen["projects"][project]
    case, = [c for c in s["cases"] if c["name"] == "common_currents"]
    profile = copy.deepcopy(s["profile"])
    profile["recommended_groups"] = frozen["recommended_groups"]
    q = dict(schema=1, extraction=dict(schema=1, profile=profile, workflow=copy.deepcopy(s["workflow"]),
             project=project, tree_fixture=frozen["tree_fixture"]),
             observed=copy.deepcopy(case["observed"]), trusted=copy.deepcopy(s["trusted"]))
    bases = [q["extraction"]["profile"]["basis"], q["observed"]["basis"], q["trusted"]["policy"]["basis"]]
    if q["extraction"]["workflow"] is not None:
        bases.append(q["extraction"]["workflow"]["basis"])
    for basis in bases:
        basis["base"] = base
    return q


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for name in ("reference-root", "tree-json", "public-root", "supplied-source-json",
                 "dedupe-reference", "observation-reference", "frozen", "extra", "output"):
        p.add_argument("--" + name, type=Path, required=True)
    a = p.parse_args()
    frozen = checked_json(a.frozen, RAW_SHA)
    extra = checked_json(a.extra, EXTRA_SHA)
    expected = {}
    for project in (ESLINT, PI):
        _, _, _, baseline, components, wanted = expectations(a.reference_root, a.tree_json, a.public_root,
            a.supplied_source_json, a.dedupe_reference, a.observation_reference, project)
        q = candidate(frozen, project, wanted["source_base"])
        equal(q, baseline["candidate_request"])
        source = frozen["projects"][project]
        for c in components:
            if c["kind"] == "eslint_mixed":
                want = extra["mixed"]["receipt"]
                exact = copy.deepcopy(q)
                response, = [r for r in exact["observed"]["responses"] if r["key"] == {"datasource":"github-tags","package_name":"actions/checkout"}]
                release, = response["response"]["response"]["raw_releases"]
                equal(release["digest"], extra["mixed"]["synthetic_action_digest"])
                release["digest"] = want["action_commit"]
                equal(exact, c["request"]["candidate_request"])
                equal(c["target"], extra["mixed"]["target_tree"])
            else:
                want = source["expected_pin_receipt"]
                equal(c["target"], source["expected_pin_target_tree"])
            equal(c["receipt"], want)
        rows = []
        for row in wanted["source_roster"]:
            members = row["source_members"]
            keys = sorted(members[0])
            equal([sorted(m) for m in members], [keys for _ in members])
            rows.append(({k:v for k,v in row.items() if k != "source_members"}
                         | dict(member_keys=keys, members_sha256=canonical_hash(members), member_count=len(members))))
        value = {k:v for k,v in wanted.items() if k not in ("source_roster", "typed_component_count", "source_maintenance_window")}
        expected[project] = dict(report=value, source_roster=rows,
            maintenance_window=wanted["source_maintenance_window"],
            typed_component_count=len(components))
    raw = (json.dumps(dict(schema=1, original_fixture_sha256=RAW_SHA, extra_fixture_sha256=EXTRA_SHA,
                           projects=expected), ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n").encode()
    a.output.write_bytes(raw)
    print(json.dumps(dict(bytes=len(raw), sha256=hashlib.sha256(raw).hexdigest(),
                          reconstructed_projects=2, source_branches=7)))


if __name__ == "__main__":
    main()
