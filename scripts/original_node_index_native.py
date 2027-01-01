"""Compare raw Node index input to its mapped releases and pinned source.

No transport, project execution, installation or provider action is involved.
The six-row historical fixture alone lacks the current Pi version. Only
the three finite augmented scenarios are full-tree source differentials.
"""
import argparse
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import subprocess

from best_practices_oracle import equal
from compare import REVISION, load, require, unique
from freeze_original_complete_tree_cargo import expected_case
from original_complete_tree_candidates_native_oracle import compare, fixture
from original_complete_tree_literals_native_oracle import COMMAND, compare_literal
from original_full_raw_pin_native_oracle import metadata_record
from original_node_index_source import (
    BRANCH, FIXTURE, INDEX_SHA, REGISTRY, SOURCE, SOURCE_SHA, body, inputs, sha, single,
)
from original_pi_node24_native import inputs as original
from original_tree_pin_lifecycle_oracle import compact_hash

WITNESS = "65f88623892d3d0663f032ed76c99f8639a67fab4a4bf3accef7f0010cb65caf"
KEY = dict(datasource="node-version", package_name="node")


def observations(root):
    archived = fixture("pi-node24-lts.reference.json", SOURCE_SHA)
    record = fixture("pi-node-index.reference.json", WITNESS)
    equal([record["node24_witness_sha256"], record["upstream_fixture_sha256"]],
          [SOURCE_SHA, INDEX_SHA])
    # The witness sorts object keys for storage; reconstruct the original
    # release_rows field order before hashing the actual supplied JSON.
    archived_rows = [{k: r[k] for k in ("version", "date", "lts")}
                     for r in archived["changelog_rows"]]
    data = inputs(root, archived_rows)
    equal({k: sha(v.encode()) for k, v in data.items()}, record["body_sha256"])
    reports = {report["scenario"]: report for report in record["source_reports"]}
    equal(list(reports), record["synthetic_catalogs"])
    require(set(data) == set(reports) | {FIXTURE})
    return record, data, reports


def rows(name, index, record):
    source = record["source_datasource"][name]
    equal([source["registryUrl"], source["sourceUrl"]], [REGISTRY, SOURCE])
    now = record["now"]
    raw = dict(key=KEY, source=dict(status="observed", url=SOURCE),
               response=dict(kind="node_index", response=dict(
                   observed_at=now - 10, registry_url=REGISTRY, body=index)))
    mapped = dict(key=KEY, source=raw["source"], response=dict(
        kind="releases", response=metadata_record({}, source, now)["response"]))
    releases = source["releases"]
    report = dict(
        body_sha256=sha(index.encode()), normalized_response_sha256=compact_hash(mapped),
        releases=len(releases),
        dated_releases=sum(r["releaseTimestamp"] is not None for r in releases),
        stable_releases=sum(r["isStable"] for r in releases),
    )
    return raw, mapped, report


def freeze(root):
    record, data, reports = observations(root)
    frozen = []
    for name, index in data.items():
        # Keep only fields the reference schema consumes. The independent
        # CLI differential below uses the exact original index bytes.
        compact = body([{k: r[k] for k in ("version", "date", "lts") if k in r}
                        for r in json.loads(index, object_pairs_hook=unique)])
        raw, _, projection = rows(name, compact, record)
        case = dict(name=name, response=raw["response"], projection=projection,
                    input_row_sha256=compact_hash(raw))
        if name != FIXTURE:
            case["expected"] = expected_case(reports[name])
        frozen.append(case)
    return dict(source_sha256=WITNESS, cases=frozen)


def call(binary, request):
    proc = subprocess.run([binary, COMMAND], input=body(request).encode(), env={},
                          capture_output=True, timeout=150)
    if proc.returncode or proc.stderr:
        raise ValueError(proc.stderr.decode(errors="replace")[-800:])
    return proc.stdout


def request(base, row):
    q = deepcopy(base)
    entry = single(q["observed"]["responses"], "key", KEY)
    equal([entry["key"], entry["source"]], [row["key"], row["source"]])
    entry["response"] = deepcopy(row["response"])
    return q


def observed_sha(q):
    observed = deepcopy(q["observed"])
    observed["responses"].sort(key=lambda r: (r["key"]["datasource"], r["key"]["package_name"]))
    return compact_hash(observed)


def equivalent(actual, transformed, q, normalized, raw, mapped, projection):
    # Raw source bytes have a distinct identity even though both release
    # consumers must receive the same effective data.
    candidate = actual["candidates"]
    old = transformed["candidates"]
    equal(candidate["node_index_projection"], projection)
    require("node_index_projection" not in old)
    equal(candidate["observation_sha256"], observed_sha(q))
    equal(old["observation_sha256"], observed_sha(normalized))
    require(candidate["observation_sha256"] != old["observation_sha256"])
    incoming = single(candidate["responses"], "key", KEY)
    projected = single(old["responses"], "key", KEY)
    equal(incoming["response_sha256"], compact_hash(raw))
    equal(projected["response_sha256"], compact_hash(mapped))
    rewritten = deepcopy(actual)
    review = rewritten["candidates"]
    review.pop("node_index_projection")
    review["observation_sha256"] = old["observation_sha256"]
    single(review["responses"], "key", KEY)["response_sha256"] = projected["response_sha256"]
    equal(rewritten, transformed)


def native(root, tree, public, prior, binary, legacy):
    record, data, reports = observations(root)
    _, local, _, _ = original(root, tree, public, prior)
    base = local["candidate_request"]
    results = []
    for name, index in data.items():
        raw, mapped, projection = rows(name, index, record)
        q = request(base, raw)
        normalized = request(base, mapped)
        old = call(legacy, normalized)
        require(call(binary, normalized) == old)
        actual = load(call(binary, q))
        equivalent(actual, load(old), q, normalized, raw, mapped, projection)
        candidate = actual["candidates"]
        row = dict(name=name, projection=projection, input_row_sha256=compact_hash(raw),
                   observation_sha256=observed_sha(q), legacy_output_sha256=sha(old),
                   legacy_normalized_bytes_equal=True)
        if name == FIXTURE:
            require(not candidate["finite_complete_tree_source_candidate_complete"])
            dep = single(candidate["occurrence_reviews"], "manager", "nodenv")
            equal(dep["hold_reason"], "held_nodenv_current_not_observed")
            equal(actual["source_literal_artifact_witness"], [])
            row.update(source_case=False, hold_reason=dep["hold_reason"])
        else:
            source = reports[name]
            counts = compare(candidate, q, source)
            literal = dict(compare_literal(actual, source))
            dep = single(candidate["flattened"], "source_branch_name", BRANCH)
            engine, = [v for v in candidate["occurrence_reviews"]
                       if v["manager"] == "npm" and v["name"] == "node"]
            equal(engine["proposals"], [])
            row.update(source_case=True, candidate=counts, literal=literal,
                       engine_resolution=engine["source_current"],
                       selected=dep["release"], pending_versions=dep["pending_versions"])
        results.append(row)
    return dict(
        revision=REVISION, source_sha256=WITNESS,
        binary_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),
        legacy_binary_sha256=hashlib.sha256(legacy.read_bytes()).hexdigest(),
        results=results, source_native_differences=0, actual_registry_verified=False,
        complete_registry_history=False, project_runtime_verified=False,
        local_lifecycle_checked=False, artifact_complete=False, remote_stage=False,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference-root", required=True, type=Path)
    for name in ("tree-json", "public-root", "supplied-source-json", "legacy-binary"):
        parser.add_argument("--" + name, type=Path)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--freeze", type=Path)
    mode.add_argument("--binary", type=Path)
    a = parser.parse_args()
    if a.freeze:
        raw = json.dumps(freeze(a.reference_root), ensure_ascii=False, sort_keys=True, indent=2)
        with a.freeze.open("xb") as f:
            f.write((raw + "\n").encode())
    else:
        if not all((a.tree_json, a.public_root, a.supplied_source_json, a.legacy_binary)):
            parser.error("the native comparison needs both binaries and all pinned inputs")
        print(json.dumps(native(a.reference_root, a.tree_json, a.public_root,
                                a.supplied_source_json, a.binary.resolve(),
                                a.legacy_binary.resolve()), indent=2))


if __name__ == "__main__":
    main()
