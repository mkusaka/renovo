"""Compare single-owner NuGet manifests to the fixed V3 source trace.

Only the supplied form reads registration data. The existing flat label
and standalone inventory commands are independent byte-for-byte controls.
"""
import argparse
from datetime import datetime
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from github_release_literal_native import command, sha
from nuget_v3_registration_source import (
    ARCHIVES, CAKE, FILES, NODE_SHA, PACKAGE, PAKET, PROJECT, REGISTRY, SCRIPT_FILES, TOOLS,
    check, ready, upstream,
)

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/nuget-v3-registration.reference.json"
SOURCE_SHA = "18984646d394524d43509eafc97f61ee3f4c057327976a78120cd61ddeb85f11"
SCRIPT_REFERENCE = REFERENCE.with_name("nuget-paket-cake.reference.json")
SCRIPT_SHA = "e9463cb82ded05ac9e22c55e5c57b8ec10ffdba24258180a8b3d228f579e1477"
MANAGERS = {PROJECT: "nuget", TOOLS: "dotnet-tools", PAKET: "paket", CAKE: "cake"}


def request(case, data, *, legacy):
    q = dict(files={case["file"]: case["manifest"]}, releases={}, time=dict(now=case["now"]),
             config=json.dumps(case["config"], sort_keys=True))
    if legacy:
        # Only the supplied Cake route consumes explicit NuGet bump.
        # Preserve the old flat-label default separately. A second
        # control below checks the original explicit-bump hold.
        if case["file"] == CAKE:
            q["config"] = json.dumps({k: v for k, v in case["config"].items()
                                      if k != "rangeStrategy"}, sort_keys=True)
        key = "nuget:" + PACKAGE
        releases = data["records"][case["file"]]["observed"]["catalog"]["releases"]
        dates = {r["version"]: int(datetime.fromisoformat(r["releaseTimestamp"]).timestamp())
                 for r in releases if r.get("releaseTimestamp") and r["version"].count(".") == 2
                 and "-" not in r["version"]}
        q["releases"][key] = sorted(dates)
        q["time"]["published"] = {key: dates}
    else:
        query = dict(packageName=PACKAGE, registryUrl=REGISTRY)
        q["nuget_v3_registration"] = dict(observed_at=case["now"], query=query, responses=data["responses"])
    return q


def inventories(binary, data, file):
    labels = [r["version"] for r in data["records"][file]["observed"]["catalog"]["releases"]]
    require(len(labels) == 6)
    proc = subprocess.run([binary, "releases", "nuget"], env={},
                          input=json.dumps({"versions": labels}).encode(),
                          check=True, capture_output=True, timeout=20)
    require(not proc.stderr and json.loads(proc.stdout) == sorted(labels))
    return {"nuget": sha(proc.stdout)}


def cycle(binary, case, data, *, legacy=False):
    file = case["file"]
    manager = MANAGERS[file]
    q = request(case, data, legacy=legacy)
    plan, first = command(binary, ["plan"], q)
    require(plan["schema"] == 1 and plan["dependencies"] == 1 and not plan["warnings"])
    output = [first]
    selected = None
    if plan["groups"]:
        (group,) = plan["groups"]
        (job,) = group["jobs"]
        (change,) = job["updates"]
        require(group["checked_files"] == [file] and job["manager"] == manager)
        require(change["dep"] == dict(file=file, manager=manager, datasource="nuget",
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


def explicit_flat_bump(binary, case, data):
    q = request(case, data, legacy=True)
    q["config"] = json.dumps(case["config"], sort_keys=True)
    proc = subprocess.run([binary, "plan"], env={}, input=json.dumps(q).encode(),
                          check=False, capture_output=True, timeout=20)
    require(proc.returncode == 1 and not proc.stdout and
            proc.stderr.strip() == b"renovo: invalid or unsupported config")
    return sha(proc.stderr)


def compare(binary, previous, root, *, script_owners=False):
    if script_owners:
        reference, expected, files = SCRIPT_REFERENCE, SCRIPT_SHA, SCRIPT_FILES
    else:
        reference, expected, files = REFERENCE, SOURCE_SHA, FILES
    raw = reference.read_bytes()
    require(sha(raw) == expected)
    data = load(raw)
    require(data["schema"] == 1 and data["revision"] == REVISION and data["node_sha256"] == NODE_SHA)
    require(data["archive_sha256"] == ARCHIVES and data["registry"] == REGISTRY)
    require(data["package_name"] == PACKAGE and list(data["records"]) == sorted(files))
    require(data["synthetic_manifests"] and not any(data[k] for k in
            ("restore", "sdk_execution", "live_registry", "project_code",
             "tool_execution", "artifact_download",
             "lock_worker", "stage")))
    require(upstream(root) == data["responses"])
    for file in files:
        record = data["records"][file]
        check(data["responses"], file, record["cases"], record["observed"])
    paired = None
    if previous:
        paired = inventories(previous, data, files[0])
        require(inventories(binary, data, files[0]) == paired)
    results = []
    commands = legacy_commands = 0
    for file in files:
        record = data["records"][file]
        for case, source in zip(record["cases"], record["observed"]["rows"], strict=True):
            actual = cycle(binary, case, data)
            commands += len(actual["stdout_sha256"])
            require([u["version"] for u in ready(source["first"])] ==
                    ([] if actual["selected"] is None else [actual["selected"]]))
            require(actual["after"] == source["after"] and not ready(source["replan"]))
            pending = [u["version"] for u in source["replan"]["updates"] if u["pending"]]
            row = dict(file=file, label=case["label"], result=actual, pending_source_versions=pending)
            if previous:
                old = cycle(previous, case, data, legacy=True)
                require(cycle(binary, case, data, legacy=True) == old)
                legacy_commands += 2 * len(old["stdout_sha256"])
                row.update(legacy=old, legacy_unchanged=True)
                if file == CAKE:
                    held = explicit_flat_bump(previous, case, data)
                    require(held == explicit_flat_bump(binary, case, data))
                    row["explicit_flat_bump_hold_sha256"] = held
            results.append(row)
    require(len(results) == 12 and commands == 32)
    require([v for r in results for v in r["pending_source_versions"]] == ["3.12.0"] * 4)
    extra = {}
    if script_owners:
        holds = sum("explicit_flat_bump_hold_sha256" in row for row in results)
        require(holds == (6 if previous else 0))
        extra["explicit_flat_bump_commands"] = 2 * holds
    return dict(schema=1, revision=REVISION, source_sha256=expected,
                archive_sha256=ARCHIVES, binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                full_commands=commands, legacy_commands=legacy_commands,
                inventory_commands=2 * len(paired or []), paired_inventory=paired,
                source_ready_update_differences=0, rows=results, pending_reporting_checked=False,
                synthetic_manifests=True, sdk_execution=False, restore=False,
                live_registry=False, tool_execution=False,
                project_code=False, artifact_download=False, lock_worker=False, stage=False, **extra)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", type=Path, required=True)
    cli.add_argument("--legacy-binary", type=Path)
    cli.add_argument("--reference-root", type=Path, required=True)
    cli.add_argument("--owners", choices=("project-tool", "paket-cake"), default="project-tool")
    args = cli.parse_args()
    print(json.dumps(compare(args.binary.resolve(),
                             args.legacy_binary.resolve() if args.legacy_binary else None,
                             args.reference_root.resolve(),
                             script_owners=args.owners == "paket-cake"), indent=2))


if __name__ == "__main__":
    main()
