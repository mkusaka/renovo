"""Compare ordinary NVM and nodenv plan, patch and fresh lookup.

The index observations are reconstructed from the original fixed source
inputs. A legacy request is compared separately, across all its groups;
a label-only plan is allowed to have more groups than the source.
"""
import argparse
from copy import deepcopy
from datetime import datetime
import hashlib
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from original_node_index_native import WITNESS, observations
from original_node_index_source import REGISTRY

SOURCE = Path(__file__).resolve().parents[1] / "fixtures/node-literal-index.reference.json"
SOURCE_SHA = "b3613531acbd93f8f8b0fdc774b84879be9310fdb6c00153f1668f0e2b9fd376"
KEY = "node-version:node"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def request(case, now):
    return dict(
        files={case["packageFile"]: case["manifest"], "README.md": "unchanged\n"},
        time=dict(now=now), releases={}, config=json.dumps(case["config"], sort_keys=True))


def labels(case, now, adapted):
    q = request(case, now)
    releases = adapted[case["index"]]["releases"]
    q["releases"][KEY] = [row["version"] for row in releases]
    q["time"]["published"] = {KEY: {
        row["version"]: int(datetime.fromisoformat(
            row["releaseTimestamp"].replace("Z", "+00:00")).timestamp())
        for row in releases if row["releaseTimestamp"] is not None
    }}
    return q


def cycle(binary, case, q):
    hashes = []
    file = case["packageFile"]
    manager = case["manager"]

    def command(payload, *args):
        result = subprocess.run([binary, *args], input=json.dumps(payload).encode(),
                                capture_output=True, check=True, timeout=20, env={})
        require(not result.stderr)
        hashes.append(sha(result.stdout))
        return load(result.stdout)

    def plan(payload):
        report = command(payload, "plan")
        require(report["schema"] == 1 and report["dependencies"] == 1)
        require(report["warnings"] == [])
        groups = []
        for group in report["groups"]:
            job, = group["jobs"]
            update, = job["updates"]
            require(group["checked_files"] == [file] and job["manager"] == manager)
            dep = update["dep"]
            require(dep == dict(file=file, manager=manager, datasource="node-version",
                                name="node", current=dep["current"]))
            groups.append((group["name"], dep["current"], update["next"]))
        return groups

    choices = []
    for name, current, selected in plan(q):
        require(current == case["current"])
        edited = command(q, "patch", name)
        require(list(edited) == [file] and edited[file] != case["manifest"])
        revised = deepcopy(q)
        revised["files"].update(edited)
        following = plan(revised)
        require(all(value == selected for _, value, _ in following))
        choices.append(dict(selected=selected, literal_sha256=sha(edited[file].encode()),
                            remaining_ready=[target for _, _, target in following]))
    require(choices and len(hashes) == 1 + 2 * len(choices))
    return dict(choices=choices, stdout_sha256=hashes)


def replay(root, binary, legacy):
    raw = SOURCE.read_bytes()
    require(sha(raw) == SOURCE_SHA)
    source = load(raw)
    require(source["revision"] == REVISION and source["node_index_witness_sha256"] == WITNESS)
    require(not source["live_registry"] and not source["stage"])
    record, indexes, _ = observations(root)
    require(source["index_sha256"] == record["body_sha256"])
    require(source["observed"]["source"] == record["source_datasource"])
    now = source["now"]
    require(now == record["now"])
    results = []
    page_count = old_count = 0
    for case, observed in zip(source["cases"], source["observed"]["rows"], strict=True):
        require(case["label"] == observed["label"])
        q = request(case, now)
        index = indexes[case["index"]]
        q["node_index"] = dict(observed_at=now - 10, registry_url=REGISTRY, body=index)
        current = cycle(binary, case, q)
        decision, = current["choices"]
        update, = observed["first"]["updates"]
        require(observed["first"]["currentValue"] == case["current"])
        require(not update["pending"])
        require(decision["selected"] == update["value"] == observed["replan"]["currentValue"])
        require(decision["literal_sha256"] == sha(observed["edited"].encode()))
        require(not decision["remaining_ready"])
        pending = observed["replan"]["updates"]
        require(all(entry["pending"] for entry in pending))
        require(update["waiting"] == [entry["version"] for entry in pending])
        row = dict(label=case["label"], index_sha256=sha(index.encode()), result=current,
                   pending_source_versions=update["waiting"])
        page_count += len(current["stdout_sha256"])
        if legacy is not None:
            old = labels(case, now, record["source_datasource"])
            before = cycle(legacy, case, old)
            after = cycle(binary, case, old)
            require(before == after)
            old_count += len(before["stdout_sha256"]) + len(after["stdout_sha256"])
            row.update(legacy_unchanged=True, legacy=before)
        results.append(row)
    require(len(results) == 12 and page_count == 36)
    require(sum(bool(r["pending_source_versions"]) for r in results) == 2)
    return dict(schema=1, revision=REVISION, source_sha256=SOURCE_SHA,
                node_index_witness_sha256=WITNESS, binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(legacy.read_bytes()) if legacy else None,
                new_index_commands=page_count, legacy_wire_commands=old_count,
                rows=results, source_ready_update_differences=0, pending_reporting_checked=False,
                live_registry=False, runtime_installation=False, remote_stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--reference-root", required=True, type=Path)
    cli.add_argument("--binary", required=True, type=Path)
    cli.add_argument("--legacy-binary", type=Path)
    args = cli.parse_args()
    legacy = args.legacy_binary.resolve(strict=True) if args.legacy_binary else None
    print(json.dumps(replay(args.reference_root.resolve(strict=True),
                            args.binary.resolve(strict=True), legacy), indent=2))


if __name__ == "__main__":
    main()
