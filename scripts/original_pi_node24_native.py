"""Full Pi candidate/literal differential for the fixed Node 24 source case.

No registry, project, runtime installation, lock worker or provider action.
The ordinary source branch and its four siblings are compared together.
"""
import argparse
from copy import deepcopy
import hashlib
import json
from pathlib import Path

from best_practices_oracle import PI, equal
from compare import REVISION, require
from original_complete_tree_candidates_native_oracle import compare, fixture
from original_complete_tree_full_fixture import checked
from original_complete_tree_literals_native_oracle import compare_literal, invoke
from original_complete_tree_source_oracle import read_prior
from original_full_raw_pin_native_oracle import metadata_record
from original_pi_node24_source import ARCHIVE_SHA, BRANCH, CURRENT, PATH, SCENARIO, TARGET, single
from original_tree_pin_lifecycle_oracle import (
    LOCAL_BASE, SOURCE_BASE, SOURCE_TREE, compact_hash, expected_tree, payload_for, sha,
)

SOURCE_SHA = "543eafaefe27c61c45eb955bf1def98c8d63640862dcfcf4b9fb3427cd3dae3f"
CATALOG_SHA = "aaa6a993d97f331d98fab7919298fef21eb0d20176c802c08c35f2d2a0f28212"


def inputs(root, tree, public, prior):
    record = fixture("pi-node24-lts.reference.json", SOURCE_SHA)
    equal([record[k] for k in ("project", "scenario", "source_commit", "source_tree",
                               "source_blobs", "archive_sha256")],
          [PI, SCENARIO, SOURCE_BASE, SOURCE_TREE, 20, ARCHIVE_SHA])
    require(record["synthetic_release_catalog"] and record["engine_22_baseline_synthetic"])
    require(not any(record[k] for k in ("runtime_verified", "actual_registry_verified",
                                         "exact_release_time_verified", "artifact_complete",
                                         "executable", "remote_stage")))
    catalog = record["catalog"]
    equal(catalog["response_catalogs_sha256"], CATALOG_SHA)
    equal(sha(json.dumps(catalog["responses"], ensure_ascii=False, sort_keys=True,
                         separators=(",", ":"))), CATALOG_SHA)
    source, rows, files = checked(tree, public)[PI]
    equal([source["commit"], source["tree"], expected_tree(rows, {})],
          [SOURCE_BASE, SOURCE_TREE, SOURCE_TREE])
    local = payload_for(files, root, tree, read_prior(prior), "common_currents")
    request = local["candidate_request"]
    # The existing Pi payload already binds the real source commit in all
    # four bases. Only the shared Node response changes for this case.
    data = single(catalog["responses"], "key", "node-version|node")["response"]
    by_key = dict(datasource="node-version", package_name="node")
    item = single(request["observed"]["responses"], "key", by_key)
    equal(item["source"], dict(status="observed", url=data["sourceUrl"]))
    value = metadata_record({}, data, request["observed"]["now"])["response"]
    equal(item["response"]["kind"], "releases")
    equal(value["raw_releases"][0], item["response"]["response"]["raw_releases"][0])
    item["response"]["response"] = value
    return record["source_report"], local, rows, files


def facts(source, local, rows, files):
    request = local["candidate_request"]
    observed = deepcopy(request["observed"])
    trusted = deepcopy(request["trusted"])
    observed["responses"].sort(key=lambda r: (r["key"]["datasource"], r["key"]["package_name"]))
    trusted["policy"]["allowed_options"].sort()
    branch = single(source["branches"], "name", BRANCH)
    member, = branch["members"]
    edit, = single(source["source_literal_artifact_witness"], "branch", BRANCH)["changed_files"]
    engine, = [r for r in source["observed"] if r["manager"] == "npm" and r["name"] == "node"]
    equal([member["file"], member["current_value"], member["value"], member["pending"]],
          [PATH, CURRENT, TARGET, False])
    equal([engine["source_current"], engine["updates"]], ["v" + TARGET, []])
    equal([edit["contents"], files[PATH], edit["path"]], [TARGET + "\n", CURRENT + "\n", PATH])
    return dict(
        source_base=SOURCE_BASE, source_tree=SOURCE_TREE, local_base=LOCAL_BASE,
        source_branch=BRANCH, source_observation_sha256=compact_hash(observed),
        source_trusted_sha256=compact_hash(trusted), old_value=CURRENT, new_value=TARGET,
        old_file_sha256=edit["before_sha256"], new_file_sha256=edit["after_sha256"],
        engine_resolution=engine["source_current"], target_tree=expected_tree(rows, {PATH: edit["contents"]}),
        source_witness_sha256=SOURCE_SHA, catalog_sha256=CATALOG_SHA, archive_sha256=ARCHIVE_SHA,
    )


def native(root, tree, public, prior, binary):
    source, local, rows, files = inputs(root, tree, public, prior)
    fixed = facts(source, local, rows, files)
    request = local["candidate_request"]
    report = invoke(binary, request)
    candidate = report["candidates"]
    equal([candidate["observation_sha256"], candidate["trusted_sha256"]],
          [fixed["source_observation_sha256"], fixed["source_trusted_sha256"]])
    counts = compare(candidate, request, source)
    literals = dict(compare_literal(report, source))
    equal(counts, dict(flattened=8, branches=5, members=8, first_drops=0, pending_drops=0,
                       equal_occurrences=0))
    equal(literals, dict(branches=5, steps=8, changed_files=3, source_literal_complete=4, changed=5,
                         held_lock_worker_not_invoked=2, held_source_literal_edit_failed=1))
    roster = [
        dict(branch=branch["name"], members=len(branch["member_indices"]),
             literal_complete=witness["source_literal_sequence_complete"],
             changed_paths=[file["path"] for file in witness["changed_files"]],
             operational_holds=witness["operational_holds"])
        for branch, witness in zip(candidate["branches"], report["source_literal_artifact_witness"],
                                   strict=True)
    ]
    return dict(
        revision=REVISION, binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),
        candidate=counts, literal=literals, source_roster=roster, selected=fixed,
        source_native_differences=0,
        actual_registry_verified=False, project_runtime_verified=False,
        local_lifecycle_checked=False, artifact_complete=False, remote_stage=False,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("reference-root", "tree-json", "public-root", "supplied-source-json", "binary"):
        parser.add_argument("--" + arg, required=True, type=Path)
    a = parser.parse_args()
    print(json.dumps(native(a.reference_root, a.tree_json, a.public_root,
                            a.supplied_source_json, a.binary.resolve()), indent=2))


if __name__ == "__main__":
    main()
