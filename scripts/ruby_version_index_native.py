"""Compare independent Ruby release-table pins with their source changes.

The current and prior CLIs are also compared using the older normalized
release-label wire and a separate synthetic vX_Y_Z Git tag inventory.
The legacy inventory is not an HTML reader.
"""
import argparse
from datetime import datetime
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from github_release_literal_native import command, sha
from ruby_version_index_source import (
    ARCHIVE_SHA, FILES, NAME, NODE_SHA, REGISTRY, check, ready, upstream,
)

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/ruby-version-index.reference.json"
SOURCE_SHA = "a1cd49eabc7a524fd20933f6c6b8b6afa60676307ddda4d59cc5403d13067938"


def request(file, case, data, *, legacy):
    q = dict(files={file: case["manifest"]}, releases={}, time=dict(now=case["now"]),
             config=json.dumps(case["config"], sort_keys=True))
    if legacy:
        key = "ruby-version:" + NAME
        observed = data["records"][file]["observed"]
        dates = {r["version"]: int(datetime.fromisoformat(r["releaseTimestamp"]).timestamp())
                 for r in observed["catalog"]["releases"] if r["version"] in observed["stable"]}
        q["releases"][key] = sorted(dates)
        q["time"]["published"] = {key: dates}
    else:
        package = NAME if file == ".ruby-version" else "ruby-version"
        query = dict(packageName=package, registryUrl=REGISTRY)
        q["ruby_version_index"] = dict(observed_at=case["now"], query=query,
                                       responses=data["responses"])
    return q


def inventories(binary, data):
    observed = data["records"][".ruby-version"]["observed"]
    labels = sorted(observed["stable"])
    body = [{"name": "v" + r["version"].replace(".", "_")}
            for r in observed["catalog"]["releases"]]
    p = subprocess.run([binary, "releases", "ruby-version"], env={},
                       input=json.dumps(body).encode(), check=True, capture_output=True, timeout=20)
    require(len(labels) == 4 and not p.stderr and json.loads(p.stdout) == labels)
    return {"ruby-version": sha(p.stdout)}


def cycle(binary, file, case, data, *, legacy=False):
    q = request(file, case, data, legacy=legacy)
    plan, first = command(binary, ["plan"], q)
    require(plan["schema"] == 1 and plan["dependencies"] == 1 and not plan["warnings"])
    output = [first]
    selected = None
    if plan["groups"]:
        (group,) = plan["groups"]
        (job,) = group["jobs"]
        (change,) = job["updates"]
        require(group["checked_files"] == [file] and job["manager"] == FILES[file][0])
        require(change["dep"] == dict(file=file, manager=FILES[file][0], datasource="ruby-version",
                                      name=NAME, current=case["current"]))
        selected = change["next"]
        edit, patch = command(binary, ["patch", group["name"]], q)
        require(list(edit) == [file] and edit[file] != case["manifest"])
        q["files"].update(edit)
        output.append(patch)
    second, fresh = command(binary, ["plan"], q)
    require(second["dependencies"] == 1 and not second["groups"] and not second["warnings"])
    output.append(fresh)
    return dict(selected=selected, after=q["files"][file], stdout_sha256=output)


def compare(binary, previous, root):
    raw = REFERENCE.read_bytes()
    require(sha(raw) == SOURCE_SHA)
    data = load(raw)
    require(data["schema"] == 1 and data["revision"] == REVISION and data["node_sha256"] == NODE_SHA)
    require(data["archive_sha256"] == ARCHIVE_SHA and data["registry"] == REGISTRY)
    require(data["dep_name"] == NAME and set(data["records"]) == FILES.keys())
    require(data["synthetic_manifests"] and not any(data[k] for k in
            ("sdk_execution", "live_registry", "project_code", "restore",
             "tool_execution", "artifact_download", "lock_worker", "stage")))
    require(upstream(root) == data["responses"])
    paired = None
    if previous:
        paired = inventories(previous, data)
        require(inventories(binary, data) == paired)
    results = []
    commands = legacy_commands = 0
    for file, record in data["records"].items():
        check(data["responses"], file, record["cases"], record["observed"])
        pending = []
        for case, source in zip(record["cases"], record["observed"]["rows"], strict=True):
            actual = cycle(binary, file, case, data)
            commands += len(actual["stdout_sha256"])
            require([u["version"] for u in ready(source["first"])] ==
                    ([] if actual["selected"] is None else [actual["selected"]]))
            require(actual["after"] == source["after"] and not ready(source["replan"]))
            waiting = [u["version"] for u in source["replan"]["updates"] if u["pending"]]
            pending.extend(waiting)
            row = dict(file=file, label=case["label"], result=actual, pending_source_versions=waiting)
            if previous:
                old = cycle(previous, file, case, data, legacy=True)
                require(cycle(binary, file, case, data, legacy=True) == old)
                legacy_commands += 2 * len(old["stdout_sha256"])
                row.update(legacy=old, legacy_unchanged=True)
            results.append(row)
        require(pending == ["2.6.0"] * 2)
    require(len(results) == 24 and commands == 64)
    return dict(schema=1, revision=REVISION, source_sha256=SOURCE_SHA,
                archive_sha256=ARCHIVE_SHA, binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                full_commands=commands, legacy_commands=legacy_commands,
                inventory_commands=2 * len(paired or []), paired_inventory=paired,
                source_ready_update_differences=0, rows=results, pending_reporting_checked=False,
                synthetic_manifests=True, sdk_execution=False, restore=False,
                live_registry=False, tool_execution=False,
                project_code=False, artifact_download=False, lock_worker=False, stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", type=Path, required=True)
    cli.add_argument("--legacy-binary", type=Path)
    cli.add_argument("--reference-root", type=Path, required=True)
    args = cli.parse_args()
    print(json.dumps(compare(args.binary.resolve(),
                             args.legacy_binary.resolve() if args.legacy_binary else None,
                             args.reference_root.resolve()), indent=2))


if __name__ == "__main__":
    main()
