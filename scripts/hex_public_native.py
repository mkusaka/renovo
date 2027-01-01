"""Compare the supplied public Hex observation to the pinned complete response.

Only the offline plan/patch and ordinary inventory CLIs run. The optional
previous binary checks identical old inputs, not the new metadata mode.
"""
import argparse
from datetime import datetime
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from github_release_literal_native import command, sha
from hex_public_source import BODY_SHA, NAME, REGISTRY, URL, body, check, ready

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/hex-public.reference.json"
SOURCE_SHA = "ea56916c24f224ee8bb84db57b6d64fcc41b1c529310466a002c4f123f47b904"


def request(data, case, page, *, legacy=False):
    file = case["packageFile"]
    config = dict(case["config"], versioning="hex")
    q = dict(files={file: case["manifest"], "README.md": "unchanged\n"},
             releases={}, time=dict(now=case["now"]), config=json.dumps(config, sort_keys=True))
    if legacy:
        # Do not insert the metadata mode's default buffer into the older format.
        releases = data["observed"]["catalog"]["releases"]
        key = "hex:" + NAME
        q["releases"][key] = sorted(r["version"] for r in releases)
        dates = {}
        for release in releases:
            if stamp := release.get("releaseTimestamp"):
                when = datetime.fromisoformat(stamp)
                dates[release["version"]] = int(when.timestamp()) + int(when.microsecond != 0)
        q["time"]["published"] = {key: dates}
    else:
        query = dict(packageName=NAME, registryUrl=REGISTRY, url=URL)
        q["hex_public"] = dict(observed_at=case["now"], query=query, body=page)
    return q


def inventory(binary, page):
    labels = sorted(r["version"] for r in page["releases"])
    hashes = []
    for operation in ("releases-for", "releases-for-plan"):
        # Inventory is a top-level array; the plan/patch reader requires an object.
        run = subprocess.run([binary, operation, "hex", NAME], input=json.dumps(page).encode(),
                             check=True, env={}, capture_output=True, timeout=20)
        require(not run.stderr and json.loads(run.stdout) == labels)
        hashes.append(sha(run.stdout))
    return dict(labels=labels, stdout_sha256=hashes)


def cycle(binary, case, q):
    file, manager = case["packageFile"], case["manager"]
    first, plan = command(binary, ["plan"], q)
    require(first["schema"] == 1 and first["dependencies"] == 1 and not first["warnings"])
    output = [plan]
    selected = None
    if first["groups"]:
        (group,) = first["groups"]
        (job,) = group["jobs"]
        (update,) = job["updates"]
        require(group["checked_files"] == [file] and job["manager"] == manager)
        require(update["dep"] == dict(file=file, manager=manager, datasource="hex",
                                      name=NAME, current=case["current"]))
        selected = update["next"]
        edit, patch = command(binary, ["patch", group["name"]], q)
        require(list(edit) == [file] and edit[file] != case["manifest"])
        q["files"].update(edit)
        output.append(patch)
    second, fresh = command(binary, ["plan"], q)
    require(second["dependencies"] == 1 and second["groups"] == [] and not second["warnings"])
    output.append(fresh)
    return dict(selected=selected, after=q["files"][file], stdout_sha256=output)


def compare(binary, previous, root):
    raw = REFERENCE.read_bytes()
    require(sha(raw) == SOURCE_SHA)
    data = load(raw)
    require(data["revision"] == REVISION and data["name"] == NAME)
    require(data["upstream_body_sha256"] == BODY_SHA and data["registry"] == REGISTRY)
    require(data["url"] == URL and not any(data[k] for k in
            ("live_registry", "project_code", "tool_execution", "lock_worker", "stage")))
    page = body(root)
    check(data["cases"], page, data["observed"])
    paired = None
    if previous:
        paired = inventory(previous, page)
        require(inventory(binary, page) == paired)
    results = []
    commands = legacy_commands = 0
    for case, source in zip(data["cases"], data["observed"]["rows"], strict=True):
        actual = cycle(binary, case, request(data, case, page))
        commands += len(actual["stdout_sha256"])
        edits = [u["value"] for u in ready(source["first"])]
        require(edits == ([] if actual["selected"] is None else [actual["selected"]]))
        require(actual["after"] == source["after"] and not ready(source["replan"]))
        pending = [u["version"] for u in source["replan"]["updates"] if u["pending"]]
        row = dict(label=case["label"], result=actual, pending_source_versions=pending)
        if previous:
            old = cycle(previous, case, request(data, case, page, legacy=True))
            require(cycle(binary, case, request(data, case, page, legacy=True)) == old)
            row.update(legacy=old, legacy_unchanged=True)
            legacy_commands += 2 * len(old["stdout_sha256"])
        results.append(row)
    require(len(results) == 20 and commands == 56)
    require([v for row in results for v in row["pending_source_versions"]] == ["2.5.2"] * 4)
    return dict(schema=1, revision=REVISION, source_sha256=SOURCE_SHA,
                upstream_body_sha256=BODY_SHA, binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                full_commands=commands, legacy_commands=legacy_commands,
                inventory_commands=4 if paired else 0, paired_inventory=paired,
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
