"""Replay observed npm packument decisions via ordinary plan and patch.

The reference-root option adds the complete archived bodies to the stored
compact responses. A previous binary compares ordinary labels and raw
inventory separately; neither encodes the observed latest-tag policy.
"""
import argparse
from datetime import datetime
import json
from math import ceil
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from github_release_literal_native import command, sha
from npm_packument_source import FIXTURES, PACKAGE_FILE, bodies, check, projection

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/npm-packument.reference.json"
SOURCE_SHA = "3ad8895cf10b966b2979bcc30c0d5bc4266b99b5e6a0f83934d90fabe39b0df7"


def reference():
    raw = REFERENCE.read_bytes()
    require(sha(raw) == SOURCE_SHA)
    data = load(raw)
    require(data["revision"] == REVISION and data["upstream_packuments_sha256"] == FIXTURES)
    require(not any(data[k] for k in ("live_registry", "project_code", "tool_execution", "stage")))
    require(data["package_file"] == PACKAGE_FILE and data["observed"]["requests"] == 44)
    return data


def declarations(text):
    doc = load(text)
    items = [(k, v) for section in ("dependencies", "devDependencies")
             for k, v in doc.get(section, {}).items()]
    require(len(items) == len(dict(items)) and len(items) in (1, 2))
    return dict(items)


def request(data, case, *, packages=None, inventory=None):
    require((packages is None) != (inventory is None))
    config = dict(case["config"])
    q = dict(files={PACKAGE_FILE: case["manifest"], "README.md": "untouched\n"},
             releases={}, time=dict(now=case["now"]))
    for name in declarations(case["manifest"]):
        key = "npm:" + name
        record = data["observed"]["catalogs"][name]
        if packages is not None:
            q.setdefault("npm_packuments", {})[key] = dict(
                observed_at=case["now"], query=record["query"], body=packages[name])
        else:
            # Supply the same integer age thresholds in both old-wire
            # binaries. The list carries no latest tag or deprecation flag.
            config["minimumReleaseAgeBuffer"] = "30 minutes"
            labels = inventory[name]["labels"]
            dates = {r["version"]: ceil(datetime.fromisoformat(r["published"]).timestamp())
                     for r in record["raw"]["releases"]}
            require(sorted(dates) == labels)
            q["releases"][key] = labels
            q["time"].setdefault("published", {})[key] = dates
    q["config"] = json.dumps(config, sort_keys=True)
    return q


def cycle(binary, q, source=None):
    hashes = []

    def plan_and_patch():
        before = q["files"][PACKAGE_FILE]
        pins = declarations(before)
        report, plan = command(binary, ["plan"], q)
        hashes.append(plan)
        require(report["schema"] == 1 and not report["warnings"])
        require(report["dependencies"] == len(pins))
        if not report["groups"]:
            return {}, before
        group, = report["groups"]
        job, = group["jobs"]
        require(group["checked_files"] == [PACKAGE_FILE] and job["manager"] == "npm")
        selected = {}
        for update in job["updates"]:
            name = update["dep"]["name"]
            require(name not in selected and update["dep"] == dict(
                file=PACKAGE_FILE, manager="npm", datasource="npm", name=name, current=pins[name]))
            selected[name] = update["next"]
        edit, patch = command(binary, ["patch", group["name"]], q)
        hashes.append(patch)
        require(selected and list(edit) == [PACKAGE_FILE] and edit[PACKAGE_FILE] != before)
        require(declarations(edit[PACKAGE_FILE]) == {**pins, **selected})
        return selected, edit[PACKAGE_FILE]

    selected, after = plan_and_patch()
    partial = None
    if source is not None:
        ready = {d["packageName"]: u["version"] for d in source["first"]
                 for u in d["updates"] if not u["pending"]}
        require(len(ready) == len(source["edits"]) and ready == selected and after == source["after"])
        require(declarations(after) == {d["packageName"]: d["current"] for d in source["replan"]})
        require(all(u["pending"] for d in source["replan"] for u in d["updates"]))
        if len(source["edits"]) == 2:
            initial = source["edits"][0]
            q["files"][PACKAGE_FILE] = initial["after"]
            del ready[source["first"][initial["depIndex"]]["packageName"]]
            partial, finished = plan_and_patch()
            require(partial == ready and finished == after)
    q["files"][PACKAGE_FILE] = after
    require(plan_and_patch() == ({}, after))
    return dict(selected=selected, remaining_after_first=partial,
                after_sha256=sha(after.encode()), stdout_sha256=hashes)


def inventory(binary, package):
    process = subprocess.run([binary, "releases", "npm"], input=json.dumps(package).encode(),
                             env={}, capture_output=True, check=True, timeout=20)
    labels = json.loads(process.stdout)
    require(not process.stderr and labels == sorted(package["versions"]))
    return dict(labels=labels, stdout_sha256=sha(process.stdout))


def compare(binary, previous, root):
    data = reference()
    compact = data["packuments"]
    if root:
        full = bodies(root)
        projected = {key: projection(body) for key, body in full.items()}
        require(projected == compact)
        # Use the original insertion order when checking raw release order.
        check(data["cases"], projected, data["observed"])
    else:
        full = None
    inventories = {}
    if previous:
        for name, package in (full or compact).items():
            old = inventory(previous, package)
            require(inventory(binary, package) == old)
            inventories[name] = old
    commands = legacy_commands = 0
    rows = []
    for case, source in zip(data["cases"], data["observed"]["rows"], strict=True):
        require(case["label"] == source["label"])
        actual = cycle(binary, request(data, case, packages=compact), source)
        commands += len(actual["stdout_sha256"])
        pending = {d["packageName"]: u["version"] for d in source["replan"] for u in d["updates"]}
        row = dict(label=case["label"], result=actual, pending_source_versions=pending)
        if full:
            require(cycle(binary, request(data, case, packages=full), source) == actual)
            row["original_body_unchanged"] = True
        if previous:
            old = cycle(previous, request(data, case, inventory=inventories))
            require(cycle(binary, request(data, case, inventory=inventories)) == old)
            legacy_commands += 2 * len(old["stdout_sha256"])
            row.update(legacy_unchanged=True, legacy=old)
        rows.append(row)
    require(len(rows) == 9 and commands == 27)
    require(sorted(len(r["result"]["selected"]) for r in rows) == [0, 0] + [1] * 6 + [2])
    require([r["pending_source_versions"] for r in rows if r["pending_source_versions"]]
            == [{"coffeelint": "1.16.0"}] * 3)
    return dict(revision=REVISION, source_sha256=SOURCE_SHA, rows=rows,
                binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                compact_commands=commands, full_commands=commands if full else 0,
                legacy_commands=legacy_commands, inventory_commands=2 * len(inventories),
                paired_inventory=inventories, source_ready_update_differences=0,
                pending_reporting_checked=False, live_registry=False, tool_execution=False, stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", type=Path, required=True)
    cli.add_argument("--legacy-binary", type=Path)
    cli.add_argument("--reference-root", type=Path)
    args = cli.parse_args()
    previous = args.legacy_binary.resolve(strict=True) if args.legacy_binary else None
    root = args.reference_root.resolve(strict=True) if args.reference_root else None
    print(json.dumps(compare(args.binary.resolve(strict=True), previous, root), indent=2))


if __name__ == "__main__":
    main()
