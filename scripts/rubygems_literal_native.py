"""Compare ordinary RubyGems metadata and exact quoted declarations offline.

The synthetic pinned example supplies the three response bodies. A prior
binary can independently check the older inventory and label-only wires.
No Ruby code, registry requests, package installation or lock processing.
"""
import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from github_release_literal_native import command, sha
from rubygems_literal_source import (
    FILES, NODE_SHA, PACKAGE, REGISTRY, SPEC_SHA, VERSIONS_URL, check, ready, upstream,
)

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/rubygems-literal.reference.json"
SOURCE_SHA = "c4b1a4868e5e5187d4af0b8b52f27fb95e6ef3d1d216615f71fdc4513ad9ea31"


def request(file, case, responses, *, legacy):
    q = dict(files={file: case["manifest"]}, releases={}, time=dict(now=case["now"]),
             config=json.dumps(case["config"], sort_keys=True))
    if legacy:
        key = "rubygems:" + PACKAGE
        dates = {r["number"]: int(datetime.strptime(r["created_at"], "%Y-%m-%d")
                                  .replace(tzinfo=timezone.utc).timestamp())
                 for r in responses[VERSIONS_URL]}
        q["releases"][key] = sorted(dates)
        q["time"]["published"] = {key: dates}
    else:
        query = dict(packageName=PACKAGE, registryUrl=REGISTRY)
        q["rubygems_literal"] = dict(observed_at=case["now"], query=query, responses=responses)
    return q


def inventories(binary, responses):
    versions = responses[VERSIONS_URL]
    inputs = json.dumps(versions).encode()
    results = {}
    for operation in ("releases-for", "releases-for-plan"):
        p = subprocess.run([binary, operation, "rubygems", PACKAGE], env={}, input=inputs,
                           check=True, capture_output=True, timeout=20)
        require(not p.stderr and json.loads(p.stdout) == sorted(r["number"] for r in versions))
        results[operation] = sha(p.stdout)
    return results


def cycle(binary, manager, case, responses, *, legacy=False):
    file = FILES[manager]
    q = request(file, case, responses, legacy=legacy)
    plan, first = command(binary, ["plan"], q)
    require(plan["schema"] == 1 and plan["dependencies"] == 1 and not plan["warnings"])
    output = [first]
    selected = None
    if plan["groups"]:
        (group,) = plan["groups"]
        (job,) = group["jobs"]
        (change,) = job["updates"]
        require(group["checked_files"] == [file] and job["manager"] == manager)
        require(change["dep"] == dict(file=file, manager=manager, datasource="rubygems",
                                     name=PACKAGE, current=case["current"]))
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
    require(data["upstream_spec_sha256"] == SPEC_SHA and data["registry"] == REGISTRY)
    require(data["package_name"] == PACKAGE and data["managers"].keys() == FILES.keys())
    require(data["synthetic_upstream_example"] and data["synthetic_manifests"])
    require(not any(data[k] for k in ("live_registry", "project_code", "tool_execution",
                                      "artifact_download", "lock_worker", "stage")))
    responses = upstream(root)
    require(data["responses"] == responses)
    paired = None
    if previous:
        paired = inventories(previous, responses)
        require(inventories(binary, responses) == paired)
    results = []
    commands = legacy_commands = 0
    for manager in FILES:
        item = data["managers"][manager]
        check(manager, responses, item)
        for case, source in zip(item["cases"], item["observed"]["rows"], strict=True):
            actual = cycle(binary, manager, case, responses)
            commands += len(actual["stdout_sha256"])
            require([u["version"] for u in ready(source["first"])] ==
                    ([] if actual["selected"] is None else [actual["selected"]]))
            require(actual["after"] == source["after"] and not ready(source["replan"]))
            pending = [u["version"] for u in source["replan"]["updates"] if u["pending"]]
            row = dict(manager=manager, label=case["label"], result=actual,
                       pending_source_versions=pending)
            if previous:
                old = cycle(previous, manager, case, responses, legacy=True)
                require(cycle(binary, manager, case, responses, legacy=True) == old)
                legacy_commands += 2 * len(old["stdout_sha256"])
                row.update(legacy=old, legacy_unchanged=True)
            results.append(row)
    require(len(results) == 12 and commands == 32)
    require([v for r in results for v in r["pending_source_versions"]] == ["3.0.0"] * 4)
    return dict(schema=1, revision=REVISION, source_sha256=SOURCE_SHA,
                upstream_spec_sha256=SPEC_SHA, binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                full_commands=commands, legacy_commands=legacy_commands,
                inventory_commands=2 * len(paired or []), paired_inventory=paired,
                source_ready_update_differences=0, rows=results, pending_reporting_checked=False,
                synthetic_upstream_example=True, synthetic_manifests=True,
                live_registry=False, tool_execution=False, project_code=False,
                artifact_download=False, lock_worker=False, stage=False)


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
