"""Compare offline global.json planning to eight fixed NuGet source decisions.

(dotnet-version, dotnet-sdk) is the common datasource and package. The
original manager is NuGet; the native manager is dotnet-sdk. Legacy raw
SDK labels and the four independent channel inventories stay separate.
"""
import argparse
from datetime import datetime
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from github_release_literal_native import command, sha
from dotnet_sdk_index_source import (
    ARCHIVES, FILE, NODE_SHA, PACKAGE, REGISTRY, check, ready, upstream,
)

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/dotnet-sdk-index.reference.json"
SOURCE_SHA = "36f0a6a9de4925cb46d29d9e16552a0ec33b5b91d8dfde30cb0c7780b351d7f7"


def request(case, data, *, legacy):
    q = dict(files={FILE: case["manifest"]}, releases={}, time=dict(now=case["now"]),
             config=json.dumps(case["config"], sort_keys=True))
    if legacy:
        key = "dotnet-version:" + PACKAGE
        releases = data["observed"]["catalog"]["releases"]
        dates = {r["version"]: int(datetime.fromisoformat(r["releaseTimestamp"]).timestamp())
                 for r in releases if r["releaseTimestamp"]}
        q["releases"][key] = sorted(r["version"] for r in releases)
        q["time"]["published"] = {key: dates}
    else:
        query = dict(packageName=PACKAGE, registryUrl=REGISTRY)
        q["dotnet_sdk_index"] = dict(observed_at=case["now"], query=query, responses=data["responses"])
    return q


def inventories(binary, data):
    results = {}
    for index in data["responses"][REGISTRY]["releases-index"]:
        body = data["responses"][index["releases.json"]]
        labels = sorted(sdk["version"] for row in body["releases"] for sdk in row["sdks"])
        p = subprocess.run([binary, "releases", "dotnet-version"], env={},
                           input=json.dumps(body).encode(), check=True, capture_output=True, timeout=20)
        require(not p.stderr and json.loads(p.stdout) == labels)
        results[index["channel-version"]] = sha(p.stdout)
    require(len(results) == 4)
    return results


def cycle(binary, case, data, *, legacy=False):
    q = request(case, data, legacy=legacy)
    plan, first = command(binary, ["plan"], q)
    require(plan["schema"] == 1 and plan["dependencies"] == 1 and not plan["warnings"])
    output = [first]
    selected = None
    if plan["groups"]:
        (group,) = plan["groups"]
        (job,) = group["jobs"]
        (change,) = job["updates"]
        require(group["checked_files"] == [FILE] and job["manager"] == "dotnet-sdk")
        require(change["dep"] == dict(file=FILE, manager="dotnet-sdk", datasource="dotnet-version",
                                      name=PACKAGE, current=case["current"]))
        selected = change["next"]
        edit, patch = command(binary, ["patch", group["name"]], q)
        require(list(edit) == [FILE] and edit[FILE] != case["manifest"])
        q["files"].update(edit)
        output.append(patch)
    second, fresh = command(binary, ["plan"], q)
    require(second["dependencies"] == 1 and not second["groups"] and not second["warnings"])
    output.append(fresh)
    return dict(selected=selected, after=q["files"][FILE], stdout_sha256=output)


def compare(binary, previous, root):
    raw = REFERENCE.read_bytes()
    require(sha(raw) == SOURCE_SHA)
    data = load(raw)
    require(data["schema"] == 1 and data["revision"] == REVISION and data["node_sha256"] == NODE_SHA)
    require(data["archive_sha256"] == ARCHIVES and data["registry"] == REGISTRY)
    require(data["package_name"] == PACKAGE and data["file"] == FILE)
    require(data["synthetic_manifests"] and not any(data[k] for k in
            ("network_discovery", "sdk_execution", "live_registry", "project_code",
             "tool_execution", "artifact_download",
             "lock_worker", "stage")))
    require(upstream(root) == data["responses"])
    check(data["responses"], data["cases"], data["observed"])
    paired = None
    if previous:
        paired = inventories(previous, data)
        require(inventories(binary, data) == paired)
    results = []
    commands = legacy_commands = 0
    for case, source in zip(data["cases"], data["observed"]["rows"], strict=True):
        actual = cycle(binary, case, data)
        commands += len(actual["stdout_sha256"])
        require([u["version"] for u in ready(source["first"])] ==
                ([] if actual["selected"] is None else [actual["selected"]]))
        require(actual["after"] == source["after"] and not ready(source["replan"]))
        pending = [u["version"] for u in source["replan"]["updates"] if u["pending"]]
        row = dict(label=case["label"], result=actual, pending_source_versions=pending)
        if previous:
            old = cycle(previous, case, data, legacy=True)
            require(cycle(binary, case, data, legacy=True) == old)
            legacy_commands += 2 * len(old["stdout_sha256"])
            row.update(legacy=old, legacy_unchanged=True)
        results.append(row)
    require(len(results) == 8 and commands == 22)
    require([v for r in results for v in r["pending_source_versions"]] == ["6.0.401"] * 2)
    return dict(schema=1, revision=REVISION, source_sha256=SOURCE_SHA,
                archive_sha256=ARCHIVES, binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                full_commands=commands, legacy_commands=legacy_commands,
                inventory_commands=2 * len(paired or []), paired_inventory=paired,
                source_ready_update_differences=0, rows=results, pending_reporting_checked=False,
                synthetic_manifests=True, sdk_execution=False, network_discovery=False,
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
