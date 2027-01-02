"""Compare eight archived Flutter-version decisions with offline FVM edits.

The upstream query package is flutter/flutter. Legacy normalized labels
use the local key flutter-version:flutter and whole-second timestamps.
Those labels and the raw stable inventory are checked for regressions,
not used as a substitute for the source's fractional release dates.
"""
import argparse
from datetime import datetime
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from github_release_literal_native import command, sha
from fvm_linux_source import (
    ARCHIVE_SHA, FILE, INDEX, NAME, NODE_SHA, PACKAGE, REGISTRY, check, ready, upstream,
)

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/fvm-linux.reference.json"
SOURCE_SHA = "fe437630adf2f4ef86a1b811f73b4d7eb4e530707ae3c7647bac5d5e8304bfff"


def request(case, data, *, legacy):
    q = dict(files={FILE: case["manifest"]}, releases={}, time=dict(now=case["now"]),
             config=json.dumps(case["config"], sort_keys=True))
    if legacy:
        key = "flutter-version:" + NAME
        releases = data["observed"]["catalog"]["releases"]
        dates = {r["version"]: int(datetime.fromisoformat(r["releaseTimestamp"]).timestamp())
                 for r in releases if r["isStable"]}
        q["releases"][key] = sorted(dates)
        q["time"]["published"] = {key: dates}
    else:
        query = dict(packageName=PACKAGE, registryUrl=REGISTRY)
        q["fvm_linux"] = dict(observed_at=case["now"], query=query, responses=data["responses"])
    return q


def inventories(binary, data):
    body = data["responses"][INDEX]
    labels = sorted(r["version"] for r in body["releases"] if r["channel"] == "stable")
    p = subprocess.run([binary, "releases", "flutter-version"], env={},
                       input=json.dumps(body).encode(), check=True, capture_output=True, timeout=20)
    require(len(labels) == 10 and not p.stderr and json.loads(p.stdout) == labels)
    return {"flutter-version": sha(p.stdout)}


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
        require(group["checked_files"] == [FILE] and job["manager"] == "fvm")
        require(change["dep"] == dict(file=FILE, manager="fvm", datasource="flutter-version",
                                      name=NAME, current=case["current"]))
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
    require(data["archive_sha256"] == ARCHIVE_SHA and data["registry"] == REGISTRY)
    require(data["package_name"] == PACKAGE and data["dep_name"] == NAME and data["file"] == FILE)
    require(data["synthetic_manifests"] and not any(data[k] for k in
            ("sdk_execution", "live_registry", "project_code",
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
    require(len(results) == 8 and commands == 21)
    require([v for r in results for v in r["pending_source_versions"]] == ["2.10.3"] * 4)
    return dict(schema=1, revision=REVISION, source_sha256=SOURCE_SHA,
                archive_sha256=ARCHIVE_SHA, binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                full_commands=commands, legacy_commands=legacy_commands,
                inventory_commands=2 * len(paired or []), paired_inventory=paired,
                source_ready_update_differences=0, rows=results, pending_reporting_checked=False,
                synthetic_manifests=True, sdk_execution=False,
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
