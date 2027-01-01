"""Compare supplied PyPI release data to the pinned Python lookup and edits.

With --reference-root, verify the original project bodies as well as the
compact schema projection. --legacy-binary separately compares label-only
inputs and file availability, not metadata-aware selection.
"""
import argparse
from datetime import datetime
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from github_release_literal_native import command, sha
from pypi_project_source import FIXTURES, projects

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/pypi-project.reference.json"
SOURCE_SHA = "fb3e006f171ed55610cad74336598ae17e054159871a431d8cffc5054905ea1f"


def request(data, case, *, body=None, labels=None):
    """Build the normal plan input, not a manager-specific command."""
    require((body is None) != (labels is None))
    key = "pypi:" + case["packageName"]
    record = data["observed"]["catalogs"][case["project"]]
    q = dict(files={case["packageFile"]: case["manifest"], "README.md": "unchanged\n"},
             releases={}, time=dict(now=case["now"]), config=json.dumps(case["config"], sort_keys=True))
    if body is not None:
        q["pypi_projects"] = {key: dict(observed_at=case["now"], query=record["query"], body=body)}
    else:
        # Supply the same dates to both label-only binaries. Unlike the
        # project path, these lists cannot encode isDeprecated.
        q["releases"][key] = labels
        dates = {r["version"]: int(datetime.fromisoformat(r["releaseTimestamp"]).timestamp())
                 for r in record["raw"]["releases"] if r["version"] in labels}
        require(len(dates) == len(labels))
        q["time"]["published"] = {key: dates}
    return q


def cycle(binary, case, q):
    first, plan = command(binary, ["plan"], q)
    require(first["schema"] == 1 and first["dependencies"] == 1 and not first["warnings"])
    path = case["packageFile"]
    output = [plan]
    selected = None
    if first["groups"]:
        (group,) = first["groups"]
        (job,) = group["jobs"]
        (update,) = job["updates"]
        dep = update["dep"]
        require(group["checked_files"] == [path] and job["manager"] == case["manager"])
        require(dep["file"] == path and dep["manager"] == case["manager"])
        require(dep["datasource"] == "pypi" and dep["name"] == case["packageName"])
        require(dep["current"] == case["current"])
        selected = update["next"]
        edit, patch = command(binary, ["patch", group["name"]], q)
        require(list(edit) == [path] and edit[path] != case["manifest"])
        q["files"].update(edit)
        output.append(patch)
    # If nothing was ready, compare the unchanged manifest a second time.
    second, fresh = command(binary, ["plan"], q)
    require(second["dependencies"] == 1 and not second["groups"] and not second["warnings"])
    output.append(fresh)
    return dict(selected=selected, after=q["files"][path], stdout_sha256=output)


def inventory(binary, project):
    p = subprocess.run([binary, "releases", "pypi"], input=json.dumps(project).encode(),
                       env={}, capture_output=True, check=True, timeout=20)
    labels = json.loads(p.stdout)
    require(not p.stderr and labels == sorted(
        v for v, files in project["releases"].items() if any(not f.get("yanked") for f in files)))
    return dict(labels=labels, stdout_sha256=sha(p.stdout))


def compare(binary, previous, root):
    raw = REFERENCE.read_bytes()
    require(sha(raw) == SOURCE_SHA)
    data = load(raw)
    require(data["revision"] == REVISION and data["upstream_projects_sha256"] == FIXTURES)
    require(not any(data[k] for k in ("live_registry", "project_code", "tool_execution", "stage")))
    require(data["observed"]["requests"] == 30)
    full = projects(root) if root else None
    inventories = {}
    if previous:
        for key, project in (full or data["projects"]).items():
            old = inventory(previous, project)
            require(inventory(binary, project) == old)
            inventories[key] = old
    rows = []
    commands = legacy_commands = 0
    for case, source in zip(data["cases"], data["observed"]["rows"], strict=True):
        require(case["label"] == source["label"])
        key = case["project"]
        actual = cycle(binary, case, request(data, case, body=data["projects"][key]))
        commands += len(actual["stdout_sha256"])
        ready = [u["version"] for u in source["first"]["updates"] if not u["pending"]]
        pending = [u["version"] for u in source["replan"]["updates"] if u["pending"]]
        require(len(pending) == len(source["replan"]["updates"]))
        require(ready == ([] if actual["selected"] is None else [actual["selected"]]))
        require(source["replan"]["currentVersion"] == (actual["selected"] or case["current"]))
        require(actual["after"] == source["after"])
        row = dict(label=case["label"], result=actual, pending_source_versions=pending)
        if full:
            require(cycle(binary, case, request(data, case, body=full[key])) == actual)
            row["original_body_unchanged"] = True
        if previous:
            labels = inventories[key]["labels"]
            old = cycle(previous, case, request(data, case, labels=labels))
            require(cycle(binary, case, request(data, case, labels=labels)) == old)
            legacy_commands += 2 * len(old["stdout_sha256"])
            row.update(legacy_unchanged=True, legacy=old)
        rows.append(row)
    require(len(rows) == 15 and sum(r["result"]["selected"] is not None for r in rows) == 12)
    require([v for r in rows for v in r["pending_source_versions"]] == ["0.1.7"] * 3)
    return dict(schema=1, revision=REVISION, source_sha256=SOURCE_SHA,
                binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                compact_commands=commands, full_commands=commands if full else 0,
                legacy_commands=legacy_commands, inventory_commands=2 * len(inventories),
                paired_inventory=inventories, source_ready_update_differences=0, rows=rows,
                pending_reporting_checked=False, live_registry=False, tool_execution=False, stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", required=True, type=Path)
    cli.add_argument("--legacy-binary", type=Path)
    cli.add_argument("--reference-root", type=Path)
    args = cli.parse_args()
    previous = args.legacy_binary.resolve(strict=True) if args.legacy_binary else None
    root = args.reference_root.resolve(strict=True) if args.reference_root else None
    print(json.dumps(compare(args.binary.resolve(strict=True), previous, root), indent=2))


if __name__ == "__main__":
    main()
