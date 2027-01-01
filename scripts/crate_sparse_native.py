"""Compare ordinary Cargo sparse plan/patch/replan with pinned source results.

With --reference-root the original sparse records must match their compact
projections. --legacy-binary checks the existing API inventory and label-only
requests with the previous binary, not a second implementation of the adapter.
"""
import argparse
from datetime import datetime
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from crate_sparse_source import CONFIG, FIXTURES, MANIFEST, bodies, check, lines, projection, ready
from github_release_literal_native import command, sha

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/crate-sparse.reference.json"
SOURCE_SHA = "7003b48d3eb2861ab2a3dec6e11559a81ebf24f24ee6b76c52cecfcbf5d1b90b"


def request(data, case, *, body=None, labels=None):
    require((body is None) != (labels is None))
    name = case["name"]
    key = "crate:" + name
    source = data["observed"]["catalogs"][name]
    config = dict(case["config"], versioning="cargo")
    q = dict(files={MANIFEST: case["manifest"], "README.md": "unchanged\n"},
             releases={}, time=dict(now=case["now"]), config=json.dumps(config, sort_keys=True))
    if body is not None:
        query = dict(packageName=name, registryUrl=source["registry"], url=source["calls"][0])
        q["crate_sparse"] = {key: dict(observed_at=case["now"], query=query,
                                      config=data["controlled_config"], body=body)}
    else:
        q["releases"][key] = labels
        # A label-only request contains no adapter default age buffer.
        dates = {r["version"]: int(datetime.fromisoformat(r["releaseTimestamp"]).timestamp())
                 for r in source["source"]["releases"] if "releaseTimestamp" in r and r["version"] in labels}
        if dates:
            require(len(dates) == len(labels))
            q["time"]["published"] = {key: dates}
    return q


def inventory(binary, records):
    versions = [dict(num=r["vers"], yanked=r["yanked"]) for r in lines(records)]
    run = subprocess.run([binary, "releases", "crate"], input=json.dumps(dict(versions=versions)).encode(),
                         check=True, env={}, capture_output=True, timeout=20)
    labels = json.loads(run.stdout)
    require(not run.stderr and labels == sorted(r["num"] for r in versions if not r["yanked"]))
    return dict(labels=labels, stdout_sha256=sha(run.stdout))


def cycle(binary, case, q):
    first, plan = command(binary, ["plan"], q)
    require(first["schema"] == 1 and first["dependencies"] == 1 and not first["warnings"])
    output = [plan]
    selected = None
    if first["groups"]:
        (group,) = first["groups"]
        (job,) = group["jobs"]
        (update,) = job["updates"]
        require(group["checked_files"] == [MANIFEST] and job["manager"] == "cargo")
        require(update["dep"] == dict(file=MANIFEST, manager="cargo", datasource="crate",
                                      name=case["name"], current=case["value"]))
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
    require(data["revision"] == REVISION and data["controlled_config"] == CONFIG)
    require(data["upstream_sparse_sha256"] == FIXTURES and data["package_file"] == MANIFEST)
    require(not any(data[k] for k in ("live_registry", "project_code", "tool_execution", "stage")))
    check(data["cases"], data["records"], data["observed"])
    full = bodies(root) if root else None
    if full:
        require({k: projection(text) for k, text in full.items()} == data["records"])
    inventories = {}
    if previous:
        for name, records in data["records"].items():
            old = inventory(previous, records)
            require(inventory(binary, records) == old)
            inventories[name] = old
    rows = []
    commands = legacy_commands = 0
    for case, source in zip(data["cases"], data["observed"]["rows"], strict=True):
        name = case["name"]
        actual = cycle(binary, case, request(data, case, body=data["records"][name]))
        commands += len(actual["stdout_sha256"])
        edits = [u["value"] for u in ready(source["first"])]
        require(edits == ([] if actual["selected"] is None else [actual["selected"]]))
        require(actual["after"] == source["after"])
        pending = [u["version"] for u in source["replan"]["updates"] if u["pending"]]
        row = dict(label=case["label"], result=actual, pending_source_versions=pending)
        if full:
            require(cycle(binary, case, request(data, case, body=full[name])) == actual)
            row["original_body_unchanged"] = True
        if previous:
            labels = inventories[name]["labels"]
            old = cycle(previous, case, request(data, case, labels=labels))
            require(cycle(binary, case, request(data, case, labels=labels)) == old)
            row.update(legacy=old, legacy_unchanged=True)
            legacy_commands += 2 * len(old["stdout_sha256"])
        rows.append(row)
    require(len(rows) == 12 and commands == 30)
    require([v for row in rows for v in row["pending_source_versions"]] == ["0.1.2"] * 2)
    return dict(schema=1, revision=REVISION, source_sha256=SOURCE_SHA,
                binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                compact_commands=commands, full_commands=commands if full else 0,
                legacy_commands=legacy_commands, inventory_commands=2 * len(inventories),
                paired_inventory=inventories, source_ready_update_differences=0, rows=rows,
                pending_reporting_checked=False, live_registry=False, tool_execution=False, stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", type=Path, required=True)
    cli.add_argument("--legacy-binary", type=Path)
    cli.add_argument("--reference-root", type=Path)
    args = cli.parse_args()
    print(json.dumps(compare(args.binary.resolve(),
                             args.legacy_binary.resolve() if args.legacy_binary else None,
                             args.reference_root), indent=2))


if __name__ == "__main__":
    main()
