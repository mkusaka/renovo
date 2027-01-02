"""Compare supplied Galaxy V1 snapshots with fixed role lookups.

Only local plan/patch/readback runs. A previous binary can also replay
the old label-only inputs and the independent flat inventory formats.
"""
import argparse
from datetime import datetime
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from galaxy_role_source import BODIES, FILE, NODE_SHA, REGISTRY, check, pages, ready
from github_release_literal_native import command, sha

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/galaxy-role.reference.json"
SOURCE_SHA = "1a051a407308b947d1eecf9ae4ce7dbc1a52a82672d3d54485ce1853b1db156e"


def request(case, catalog, page, *, legacy=False):
    name = case["name"]
    q = dict(files={FILE: case["manifest"], "README.md": "unchanged\n"},
             releases={}, time=dict(now=case["now"]), config=json.dumps(case["config"], sort_keys=True))
    if legacy:
        key = "galaxy:" + name
        q["releases"][key] = sorted(r["version"] for r in catalog["releases"])
        dates = {}
        for row in catalog["releases"]:
            if stamp := row.get("releaseTimestamp"):
                when = datetime.fromisoformat(stamp)
                dates[row["version"]] = int(when.timestamp()) + int(when.microsecond != 0)
        q["time"]["published"] = {key: dates}
    else:
        query = dict(packageName=name, registryUrl=REGISTRY, url=case["url"])
        q["galaxy_role"] = dict(observed_at=case["now"], query=query, body=page)
    return q


def inventories(binary, catalogs):
    # The older mirror returns one top-level result per version, not per role.
    inputs = []
    for name, catalog in sorted(catalogs.items()):
        versions = [r["version"] for r in catalog["releases"]]
        inputs.append(("galaxy", name, dict(results=[dict(name=v) for v in versions]), versions))
    inputs.append(("galaxy-collection", "org.widget",
                   dict(data=[dict(namespace="org", name="widget", version="1.2.3")]), ["1.2.3"]))
    out = []
    for source, name, page, labels in inputs:
        for operation in ("releases-for", "releases-for-plan"):
            r = subprocess.run([binary, operation, source, name], input=json.dumps(page).encode(),
                               env={}, check=True, capture_output=True, timeout=20)
            require(not r.stderr and json.loads(r.stdout) == sorted(labels))
            out.append(dict(source=source, name=name, operation=operation, stdout_sha256=sha(r.stdout)))
    return out


def cycle(binary, case, q):
    name = case["name"]
    missing_date = case["label"].endswith("-undated")
    expected = [f"galaxy:{name}: missing release timestamp"] if missing_date else []
    initial, first_hash = command(binary, ["plan"], q)
    require(initial["schema"] == 1 and initial["dependencies"] == 1 and initial["warnings"] == expected)
    output = [first_hash]
    selected = None
    if initial["groups"]:
        (group,) = initial["groups"]
        (job,) = group["jobs"]
        (update,) = job["updates"]
        require(group["checked_files"] == [FILE] and job["manager"] == "ansible-galaxy")
        require(update["dep"] == dict(file=FILE, manager="ansible-galaxy", datasource="galaxy",
                                      name=name, current=case["current"]))
        selected = update["next"]
        edit, patch_hash = command(binary, ["patch", group["name"]], q)
        require(list(edit) == [FILE] and edit[FILE] != case["manifest"])
        q["files"].update(edit)
        output.append(patch_hash)
    second, fresh_hash = command(binary, ["plan"], q)
    require(second["dependencies"] == 1 and not second["groups"] and second["warnings"] == expected)
    output.append(fresh_hash)
    return dict(selected=selected, after=q["files"][FILE], warnings=expected, stdout_sha256=output)


def compare(binary, previous, root):
    raw = REFERENCE.read_bytes()
    require(sha(raw) == SOURCE_SHA)
    data = load(raw)
    require(data["schema"] == 1 and data["revision"] == REVISION and data["node_sha256"] == NODE_SHA)
    require(data["upstream_body_sha256"] == BODIES and data["registry"] == REGISTRY and data["file"] == FILE)
    require(not any(data[k] for k in
            ("live_registry", "project_code", "tool_execution", "lock_worker", "stage")))
    original = pages(root)
    check(data["cases"], original, data["observed"])
    catalogs = data["observed"]["catalogs"]
    old_inventory = None
    if previous:
        old_inventory = inventories(previous, catalogs)
        require(inventories(binary, catalogs) == old_inventory)
    results = []
    commands = legacy_commands = 0
    for case, source in zip(data["cases"], data["observed"]["rows"], strict=True):
        catalog = catalogs[case["name"]]
        page = original[case["name"].split(".")[1]]
        actual = cycle(binary, case, request(case, catalog, page))
        commands += len(actual["stdout_sha256"])
        require([u["value"] for u in ready(source["first"])] ==
                ([] if actual["selected"] is None else [actual["selected"]]))
        require(actual["after"] == source["after"] and not ready(source["replan"]))
        pending = [u["version"] for u in source["replan"]["updates"] if u["pending"]]
        row = dict(label=case["label"], result=actual, pending_source_versions=pending)
        if previous:
            old = cycle(previous, case, request(case, catalog, page, legacy=True))
            require(cycle(binary, case, request(case, catalog, page, legacy=True)) == old)
            row.update(legacy=old, legacy_unchanged=True)
            legacy_commands += 2 * len(old["stdout_sha256"])
        results.append(row)
    require(len(results) == 12 and commands == 30)
    require([v for row in results for v in row["pending_source_versions"]] ==
            ["1.2.0", "1.2.0", "4.22.0", "4.23.0"])
    return dict(schema=1, revision=REVISION, source_sha256=SOURCE_SHA,
                upstream_body_sha256=BODIES, binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                full_commands=commands, legacy_commands=legacy_commands,
                inventory_commands=2 * len(old_inventory or []), paired_inventory=old_inventory,
                source_ready_update_differences=0, rows=results, pending_reporting_checked=False,
                live_registry=False, tool_execution=False, project_code=False,
                lock_worker=False, stage=False)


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
