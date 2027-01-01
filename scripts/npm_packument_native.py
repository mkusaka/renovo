"""Replay observed npm packument decisions via ordinary plan and patch.

The reference-root option adds the complete archived bodies to the stored
compact responses. A previous binary compares ordinary labels and raw
inventory separately; neither encodes the observed latest-tag policy.
Use --owners for wider inputs, --scoped for scoped pins, --ranges for
simple unlocked requirements or --optional for optional declarations
alongside ordinary package metadata. Use --deno for npm imports in Deno.
"""
import argparse
from datetime import datetime
import json
from math import ceil
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from github_release_literal_native import command, sha
from npm_packument_source import (
    DENO_FILE, PACKAGE_FILE, SCOPED, bodies, check, matrix, owner_projection, projection,
)

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/npm-packument.reference.json"
SOURCE_SHA = "3ad8895cf10b966b2979bcc30c0d5bc4266b99b5e6a0f83934d90fabe39b0df7"
OWNER_REFERENCE = REFERENCE.with_name("npm-packument-owners.reference.json")
OWNER_SHA = "e3e74c1426cf334f517db807e12244c41cef84093ec5fb9b12444b9c987c6f96"
SCOPED_REFERENCE = REFERENCE.with_name("npm-packument-scoped.reference.json")
SCOPED_SHA = "4f0099c4475d5aa956ecc261d0f39dbe60add21acaa7325e23b823980a18cac3"
RANGE_REFERENCE = REFERENCE.with_name("npm-packument-ranges.reference.json")
RANGE_SHA = "185adb7e4b6d194b4b1cbc74d337df921600d87199e6f18e97d279e3f8bd2d8e"
OPTIONAL_REFERENCE = REFERENCE.with_name("npm-packument-optional.reference.json")
OPTIONAL_SHA = "f8dc40666e0d2d5bfbfa8eac21d1297a813334aacac28efa42c61851cc037813"
DENO_REFERENCE = REFERENCE.with_name("npm-packument-deno.reference.json")
DENO_SHA = "ed8026f77d0e37b3084df1eb15c591ef614655125f5b097df95fdcabac9bb5fd"


def selected_reference(owners, scoped, ranges=False, optional=False, deno=False):
    require(sum((owners, scoped, ranges, optional, deno)) <= 1)
    if deno:
        return DENO_REFERENCE, DENO_SHA
    if optional:
        return OPTIONAL_REFERENCE, OPTIONAL_SHA
    if ranges:
        return RANGE_REFERENCE, RANGE_SHA
    if scoped:
        return SCOPED_REFERENCE, SCOPED_SHA
    if owners:
        return OWNER_REFERENCE, OWNER_SHA
    return REFERENCE, SOURCE_SHA


def reference(*, owners=False, scoped=False, ranges=False, optional=False, deno=False):
    path, digest = selected_reference(owners, scoped, ranges, optional, deno)
    raw = path.read_bytes()
    require(sha(raw) == digest)
    data = load(raw)
    flags = dict(owners=owners, scoped=scoped, ranges=ranges, optional=optional, deno=deno)
    profile = matrix(**flags)
    require(data["revision"] == REVISION and data["upstream_packuments_sha256"] == profile.fixtures)
    require(not any(data[k] for k in ("live_registry", "project_code", "tool_execution", "stage")))
    require(data["package_file"] == (DENO_FILE if deno else PACKAGE_FILE))
    require(data["observed"]["requests"] == 4 * sum(profile.widths))
    if owners or scoped or ranges or optional or deno:
        schema = 3 if ranges or optional or deno else 2
        require(data["schema"] == schema and data["previous_sha256"] == SOURCE_SHA)
        if ranges or optional or deno:
            previous = {SCOPED_REFERENCE: SCOPED_SHA}
            if ranges:
                previous[OWNER_REFERENCE] = OWNER_SHA
            require(data["prior_catalogs"] == {p.name: digest for p, digest in previous.items()})
            originals = {}
            for source in previous:
                earlier = source.read_bytes()
                require(sha(earlier) == data["prior_catalogs"][source.name])
                originals.update(load(earlier)["observed"]["catalogs"])
            require(originals == data["observed"]["catalogs"])
        data["packuments"] = owner_projection(data)
        check(data["cases"], data["packuments"], data["observed"], **flags)
    return data


def declarations(text, path=PACKAGE_FILE):
    doc = load(text)
    if path == DENO_FILE:
        items = []
        for value in doc["imports"].values():
            require(value.startswith("npm:"))
            name, version = value[4:].rsplit("@", 1)
            items.append((name, version))
    else:
        require(path == PACKAGE_FILE)
        items = [(k, v) for section in ("dependencies", "devDependencies", "optionalDependencies")
                 for k, v in doc.get(section, {}).items()]
    require(items and len(items) == len(dict(items)))
    return dict(items)


def request(data, case, *, packages=None, inventory=None):
    require((packages is None) != (inventory is None))
    config = dict(case["config"])
    path = data["package_file"]
    q = dict(files={path: case["manifest"], "README.md": "untouched\n"},
             releases={}, time=dict(now=case["now"]))
    for name in declarations(case["manifest"], path):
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
    path, manager = ((DENO_FILE, "deno") if DENO_FILE in q["files"] else (PACKAGE_FILE, "npm"))
    hashes = []

    def plan_and_patch():
        before = q["files"][path]
        pins = declarations(before, path)
        report, plan = command(binary, ["plan"], q)
        hashes.append(plan)
        require(report["schema"] == 1 and not report["warnings"])
        require(report["dependencies"] == len(pins))
        if not report["groups"]:
            return {}, before
        group, = report["groups"]
        job, = group["jobs"]
        require(group["checked_files"] == [path] and job["manager"] == manager)
        selected = {}
        for update in job["updates"]:
            name = update["dep"]["name"]
            require(name not in selected and update["dep"] == dict(
                file=path, manager=manager, datasource="npm", name=name, current=pins[name]))
            selected[name] = update["next"]
        edit, patch = command(binary, ["patch", group["name"]], q)
        hashes.append(patch)
        require(selected and list(edit) == [path] and edit[path] != before)
        require(declarations(edit[path], path) == {**pins, **selected})
        return selected, edit[path]

    selected, after = plan_and_patch()
    prefixes = []
    if source is not None:
        # The CLI emits the edited requirement. A resolved newVersion
        # may have a different numeric floor from this newValue.
        ready = {d["packageName"]: u["value"] for d in source["first"]
                 for u in d["updates"] if not u["pending"]}
        require(len(ready) == len(source["edits"]) and ready == selected and after == source["after"])
        require(declarations(after, path) == {d["packageName"]: d["currentValue"] for d in source["replan"]})
        require(all(u["pending"] for d in source["replan"] for u in d["updates"]))
        for initial in source["edits"][:-1]:
            q["files"][path] = initial["after"]
            del ready[source["first"][initial["depIndex"]]["packageName"]]
            remaining, finished = plan_and_patch()
            require(remaining == ready and finished == after)
            prefixes.append(remaining)
    q["files"][path] = after
    require(plan_and_patch() == ({}, after))
    result = dict(selected=selected, remaining_after_first=prefixes[0] if prefixes else None,
                  after_sha256=sha(after.encode()), stdout_sha256=hashes)
    if source is not None and len(source["first"]) > 2:
        result["remaining_after_prefixes"] = prefixes
    return result


def inventory(binary, package):
    process = subprocess.run([binary, "releases", "npm"], input=json.dumps(package).encode(),
                             env={}, capture_output=True, check=True, timeout=20)
    labels = json.loads(process.stdout)
    require(not process.stderr and labels == sorted(package["versions"]))
    return dict(labels=labels, stdout_sha256=sha(process.stdout))


def compare(binary, previous, root, *, owners=False, scoped=False, ranges=False, optional=False, deno=False):
    flags = dict(owners=owners, scoped=scoped, ranges=ranges, optional=optional, deno=deno)
    data = reference(**flags)
    compact = data["packuments"]
    if root:
        full = bodies(root, **flags)
        projected = {key: projection(body) for key, body in full.items()}
        require(projected == compact)
        # Use the original insertion order when checking raw release order.
        check(data["cases"], projected, data["observed"], **flags)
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
    sizes = [len(r["result"]["selected"]) for r in rows]
    pending = [r["pending_source_versions"] for r in rows if r["pending_source_versions"]]
    if deno:
        require(len(rows) == 8 and commands == 28 and sizes == [1, 0, 1, 2, 3, 1, 0, 1])
        require(pending == [{"coffeelint": "1.16.0"}, {SCOPED: "0.0.35"}, {SCOPED: "0.0.35"}])
    elif optional:
        require(len(rows) == 8 and commands == 37 and sizes == [1, 2, 3, 1, 0, 3, 3, 1])
        require(pending == [{SCOPED: "0.0.35"}] * 2)
    elif ranges:
        require(len(rows) == 11 and commands == 51 and sizes == [0, 1, 0, 0, 1, 6, 2, 0, 6, 1, 1])
        require(pending == [{"typescript": "3.0.1"}] * 2)
    elif scoped:
        require(len(rows) == 7 and commands == 22 and sizes == [1, 0, 3, 1, 0, 0, 1])
        require(pending == [{SCOPED: "0.0.35"}] * 3)
    elif owners:
        require(len(rows) == 5 and commands == 36 and sizes == [2, 4, 3, 6, 0])
        require([len(r["result"]["remaining_after_prefixes"]) for r in rows] == [1, 3, 2, 5, 0])
        require(pending == [{"next": "4.2.3", "coffeelint": "1.16.0"}, {"typescript": "3.0.1"}])
    else:
        require(len(rows) == 9 and commands == 27)
        require(sorted(sizes) == [0, 0] + [1] * 6 + [2])
        require(pending == [{"coffeelint": "1.16.0"}] * 3)
    _, digest = selected_reference(owners, scoped, ranges, optional, deno)
    return dict(revision=REVISION, source_sha256=digest, rows=rows,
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
    profile = cli.add_mutually_exclusive_group()
    profile.add_argument("--owners", action="store_true", help="compare three to six direct pins")
    profile.add_argument("--scoped", action="store_true", help="compare scoped package names")
    profile.add_argument("--ranges", action="store_true", help="compare unlocked ^ and ~")
    profile.add_argument("--optional", action="store_true", help="compare optional declarations")
    profile.add_argument("--deno", action="store_true", help="compare exact Deno npm imports")
    args = cli.parse_args()
    previous = args.legacy_binary.resolve(strict=True) if args.legacy_binary else None
    root = args.reference_root.resolve(strict=True) if args.reference_root else None
    result = compare(args.binary.resolve(strict=True), previous, root,
                     owners=args.owners, scoped=args.scoped, ranges=args.ranges,
                     optional=args.optional, deno=args.deno)
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
