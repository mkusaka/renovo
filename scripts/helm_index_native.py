"""Compare Helm v3 single-chart edits with the full pinned v1 repository page.

This replay uses an existing reference checkout for data only. The optional
old binary compares prior label and inventory behavior separately. No live
registry, Helm tool, chart materialization, lock file or project execution.
"""
import argparse
from datetime import datetime
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from github_release_literal_native import command, sha
from helm_index_source import INDEX_SHA, MANIFEST, REGISTRY, body, check, ready, records

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/helm-index.reference.json"
SOURCE_SHA = "c705e626c31cc274a88f0b4d74ef427e54cd13ccd7838c7d83996f46044082da"


def request(data, case, index, *, legacy=False):
    name = case["name"]
    q = dict(files={MANIFEST: case["manifest"], "README.md": "unchanged\n"},
             releases={}, time=dict(now=case["now"]), config=json.dumps(case["config"], sort_keys=True))
    if legacy:
        # Label-only commands have no implicit provider buffer. Compare
        # these against the prior binary, not against the supplied mode.
        releases = data["observed"]["catalogs"][name]["releases"]
        key = "helm:" + name
        q["releases"][key] = sorted(r["version"] for r in releases)
        dates = {}
        for release in releases:
            when = datetime.fromisoformat(release["releaseTimestamp"])
            dates[release["version"]] = int(when.timestamp()) + int(when.microsecond != 0)
        q["time"]["published"] = {key: dates}
    else:
        query = dict(packageName=name, registryUrl=REGISTRY, url=REGISTRY + "/index.yaml")
        q["helm_index"] = dict(observed_at=case["now"], query=query, body=index)
    return q


def inventory(binary, index, chart, expected):
    result = []
    for operation in ("releases-for", "releases-for-plan"):
        run = subprocess.run([binary, operation, "helm", chart], input=index.encode(),
                             check=True, env={}, capture_output=True, timeout=20)
        require(not run.stderr and json.loads(run.stdout) == expected)
        result.append(sha(run.stdout))
    return dict(labels=expected, stdout_sha256=result)


def cycle(binary, case, q):
    first, plan = command(binary, ["plan"], q)
    require(first["schema"] == 1 and first["dependencies"] == 1 and not first["warnings"])
    output = [plan]
    selected = None
    if first["groups"]:
        (group,) = first["groups"]
        (job,) = group["jobs"]
        (update,) = job["updates"]
        require(group["checked_files"] == [MANIFEST] and job["manager"] == "helmv3")
        require(update["dep"] == dict(file=MANIFEST, manager="helmv3", datasource="helm",
                                      name=case["name"], current=case["current"]))
        selected = update["next"]
        edit, patch = command(binary, ["patch", group["name"]], q)
        require(list(edit) == [MANIFEST] and edit[MANIFEST] != case["manifest"])
        q["files"].update(edit)
        output.append(patch)
    second, fresh = command(binary, ["plan"], q)
    require(second["dependencies"] == 1 and second["groups"] == [] and not second["warnings"])
    output.append(fresh)
    return dict(selected=selected, after=q["files"][MANIFEST], stdout_sha256=output)


def compare(binary, previous, root):
    raw = REFERENCE.read_bytes()
    require(sha(raw) == SOURCE_SHA)
    data = load(raw)
    require(data["revision"] == REVISION and data["package_file"] == MANIFEST)
    require(data["upstream_index_sha256"] == INDEX_SHA and data["registry"] == REGISTRY)
    require(not any(data[k] for k in ("live_registry", "project_code", "tool_execution",
                                     "downloaded_charts", "lock_worker", "stage")))
    index = body(root)
    check(data["cases"], index, data["observed"])
    inventories = {}
    if previous:
        for chart, rows in records(index).items():
            labels = sorted(r["version"] for r in rows)
            old = inventory(previous, index, chart, labels)
            require(inventory(binary, index, chart, labels) == old)
            inventories[chart] = old
    results = []
    commands = legacy_commands = 0
    for case, source in zip(data["cases"], data["observed"]["rows"], strict=True):
        actual = cycle(binary, case, request(data, case, index))
        commands += len(actual["stdout_sha256"])
        edits = [u["value"] for u in ready(source["first"])]
        require(edits == ([] if actual["selected"] is None else [actual["selected"]]))
        require(actual["after"] == source["after"] and not ready(source["replan"]))
        pending = [u["version"] for u in source["replan"]["updates"] if u["pending"]]
        row = dict(label=case["label"], result=actual, pending_source_versions=pending)
        if previous:
            old = cycle(previous, case, request(data, case, index, legacy=True))
            require(cycle(binary, case, request(data, case, index, legacy=True)) == old)
            row.update(legacy=old, legacy_unchanged=True)
            legacy_commands += 2 * len(old["stdout_sha256"])
        results.append(row)
    require(len(results) == 12 and commands == 33)
    require([v for row in results for v in row["pending_source_versions"]]
            == ["0.2.8", "2.8.6", "2.8.6"])
    return dict(schema=1, revision=REVISION, source_sha256=SOURCE_SHA,
                upstream_index_sha256=INDEX_SHA, binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                full_commands=commands, legacy_commands=legacy_commands,
                inventory_commands=4 * len(inventories), paired_inventory=inventories,
                source_ready_update_differences=0, rows=results, pending_reporting_checked=False,
                digest_reporting_checked=False, live_registry=False, tool_execution=False,
                downloaded_charts=False, lock_worker=False, stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", type=Path, required=True)
    cli.add_argument("--legacy-binary", type=Path)
    cli.add_argument("--reference-root", type=Path, required=True)
    args = cli.parse_args()
    print(json.dumps(compare(args.binary.resolve(),
                             args.legacy_binary.resolve() if args.legacy_binary else None,
                             args.reference_root), indent=2))


if __name__ == "__main__":
    main()
