"""Compare supplied PyPI release data to the pinned Python lookup and edits.

With --reference-root, verify the original project bodies as well as the
compact schema projection. --legacy-binary separately compares label-only
inputs and file availability, not metadata-aware selection. Use
--include-multiple to compare two projects in one manifest as well.
"""
import argparse
from datetime import datetime
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from github_release_literal_native import command, sha
from pypi_project_source import FIXTURES, projects, single_receipt

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/pypi-project.reference.json"
SOURCE_SHA = "fb3e006f171ed55610cad74336598ae17e054159871a431d8cffc5054905ea1f"
MULTIPLE = REFERENCE.with_name("pypi-project-multiple.reference.json")
MULTIPLE_SHA = "f55d2253410627029e8933b1b00c39f4742750ce1f1047db0d826d6e5398ad07"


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


def pair_request(single, case, *, bodies=None, inventory=None):
    require((bodies is None) != (inventory is None))
    parts = []
    for pin in case["pins"]:
        key = pin["project"]
        if bodies is not None:
            parts.append(request(single, {**case, **pin}, body=bodies[key]))
        else:
            parts.append(request(single, {**case, **pin}, labels=inventory[key]["labels"]))
    q, second = parts
    if bodies is not None:
        q["pypi_projects"].update(second["pypi_projects"])
        require(len(q["pypi_projects"]) == 2)
    else:
        q["releases"].update(second["releases"])
        q["time"]["published"].update(second["time"]["published"])
        require(len(q["releases"]) == 2)
    return q


def pair_cycle(binary, case, q, source=None):
    path = case["packageFile"]
    originals = {pin["packageName"]: pin["current"] for pin in case["pins"]}
    hashes = []

    def plan_and_patch():
        first, plan = command(binary, ["plan"], q)
        hashes.append(plan)
        require(first["schema"] == 1 and first["dependencies"] == 2 and not first["warnings"])
        before = q["files"][path]
        selected = {}
        if not first["groups"]:
            return selected, before
        group, = first["groups"]
        job, = group["jobs"]
        require(group["checked_files"] == [path] and job["manager"] == case["manager"])
        for update in job["updates"]:
            name = update["dep"]["name"]
            require(name not in selected and update["dep"] == dict(
                file=path, manager=case["manager"], datasource="pypi",
                name=name, current=originals[name]))
            selected[name] = update["next"]
        edit, patch = command(binary, ["patch", group["name"]], q)
        hashes.append(patch)
        require(selected and list(edit) == [path] and edit[path] != before)
        return selected, edit[path]

    selected, after = plan_and_patch()
    partial = None
    if source is not None:
        ready = {dep["packageName"]: u["version"] for dep in source["first"]
                 for u in dep["updates"] if not u["pending"]}
        require(len(ready) == len(source["edits"]) and selected == ready and after == source["after"])
        for dep in source["replan"]:
            name = dep["packageName"]
            require(dep["currentVersion"] == selected.get(name, originals[name]))
            require(all(u["pending"] for u in dep["updates"]))
        # Plan independently on the source's first edit; only the unedited
        # sibling may remain ready. Do not prescribe the CLI's member order.
        if len(source["edits"]) == 2:
            edit = source["edits"][0]
            q["files"][path] = edit["after"]
            del ready[case["pins"][edit["depIndex"]]["packageName"]]
            partial, finished = plan_and_patch()
            require(partial == ready and finished == after)
    q["files"][path] = after
    require(plan_and_patch() == ({}, after))
    return dict(selected=selected, remaining_after_first=partial,
                after_sha256=sha(after.encode()), stdout_sha256=hashes)


def compare_multiple(binary, previous, root, inventory):
    raw = MULTIPLE.read_bytes()
    require(sha(raw) == MULTIPLE_SHA)
    data = load(raw)
    require(data["schema"] == 2 and data["single_pin_sha256"] == SOURCE_SHA)
    require(data["revision"] == REVISION and data["upstream_projects_sha256"] == FIXTURES)
    require(data["observed"]["requests"] == 60)
    require(not any(data[k] for k in ("live_registry", "project_code", "tool_execution", "stage")))
    single = single_receipt()
    full = projects(root) if root else None
    rows = []
    commands = legacy_commands = 0
    for case, source in zip(data["cases"], data["observed"]["rows"], strict=True):
        require(case["label"] == source["label"])
        compact = pair_request(single, case, bodies=single["projects"])
        actual = pair_cycle(binary, case, compact, source)
        commands += len(actual["stdout_sha256"])
        pending = {d["packageName"]: u["version"] for d in source["replan"] for u in d["updates"]}
        row = dict(label=case["label"], result=actual, pending_source_versions=pending)
        if full:
            require(pair_cycle(binary, case, pair_request(single, case, bodies=full), source) == actual)
            row["original_body_unchanged"] = True
        if previous:
            old = pair_cycle(previous, case, pair_request(single, case, inventory=inventory))
            require(pair_cycle(binary, case, pair_request(single, case, inventory=inventory)) == old)
            legacy_commands += 2 * len(old["stdout_sha256"])
            row.update(legacy_unchanged=True, legacy=old)
        rows.append(row)
    require(len(rows) == 15 and commands == 60)
    require(sum(len(r["result"]["selected"]) for r in rows) == 21)
    require(sum(bool(r["result"]["remaining_after_first"]) for r in rows) == 9)
    require([v for r in rows for v in r["pending_source_versions"].values()] == ["0.1.7"] * 9)
    return dict(source_sha256=MULTIPLE_SHA, rows=rows, compact_commands=commands,
                full_commands=commands if full else 0, legacy_commands=legacy_commands)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", required=True, type=Path)
    cli.add_argument("--legacy-binary", type=Path)
    cli.add_argument("--reference-root", type=Path)
    cli.add_argument("--include-multiple", action="store_true")
    args = cli.parse_args()
    previous = args.legacy_binary.resolve(strict=True) if args.legacy_binary else None
    root = args.reference_root.resolve(strict=True) if args.reference_root else None
    binary = args.binary.resolve(strict=True)
    result = compare(binary, previous, root)
    if args.include_multiple:
        result["multiple"] = compare_multiple(binary, previous, root, result["paired_inventory"])
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
