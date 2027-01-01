"""Replay observed npm packument decisions via ordinary plan and patch.

The reference-root option adds the complete archived bodies to the stored
compact responses. A previous binary compares ordinary labels and raw
inventory separately; neither encodes the observed latest-tag policy.
Use --owners for wider inputs, --scoped for scoped pins, --ranges for
simple unlocked requirements or --optional for optional declarations
alongside ordinary package metadata. Use --deno for npm imports in Deno.
Use --multi to compare independent paths both together and separately.
Use --aliases for exact npm: pins with distinct local and registry names.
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
    DENO_FILE, PACKAGE_FILE, SCOPED, bodies, check, matrix, multi_snapshots, owner_projection, projection,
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
ALIAS_REFERENCE = REFERENCE.with_name("npm-packument-aliases.reference.json")
ALIAS_SHA = "b5428e261fcba7ef0b1a5cda6f324e8e63d7e5d98e9b164e0b4d6c1b8960c36e"
MULTI_REFERENCE = REFERENCE.with_name("npm-packument-multi.reference.json")
MULTI_SHA = "089eaaf7586881a3d0757d12f9c30bc05a7efe28aedc79eb6b077ad1218a07cb"


def selected_reference(owners, scoped, ranges=False, optional=False, deno=False, multi=False, aliases=False):
    require(sum((owners, scoped, ranges, optional, deno, multi, aliases)) <= 1)
    if aliases:
        return ALIAS_REFERENCE, ALIAS_SHA
    if multi:
        return MULTI_REFERENCE, MULTI_SHA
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


def reference(*, owners=False, scoped=False, ranges=False, optional=False, deno=False, multi=False, aliases=False):
    path, digest = selected_reference(owners, scoped, ranges, optional, deno, multi, aliases)
    raw = path.read_bytes()
    require(sha(raw) == digest)
    data = load(raw)
    flags = dict(owners=owners, scoped=scoped, ranges=ranges, optional=optional,
                 deno=deno, multi=multi, aliases=aliases)
    profile = matrix(**flags)
    require(data["revision"] == REVISION and data["upstream_packuments_sha256"] == profile.fixtures)
    require(not any(data[k] for k in ("live_registry", "project_code", "tool_execution", "stage")))
    if multi:
        require("package_file" not in data and "snapshots" in data)
    else:
        require(data["package_file"] == (DENO_FILE if deno else PACKAGE_FILE))
    require(data["observed"]["requests"] == 4 * sum(profile.widths))
    if owners or scoped or ranges or optional or deno or multi or aliases:
        schema = 4 if multi else 3 if ranges or optional or deno or aliases else 2
        require(data["schema"] == schema and data["previous_sha256"] == SOURCE_SHA)
        if ranges or optional or deno or multi or aliases:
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


def declarations(text, path=PACKAGE_FILE, *, aliases=False):
    doc = load(text)
    if path == DENO_FILE:
        items = []
        for value in doc["imports"].values():
            require(value.startswith("npm:"))
            name, version = value[4:].rsplit("@", 1)
            items.append((name, version))
    else:
        require(Path(path).name == PACKAGE_FILE)
        items = [(k, v) for section in ("dependencies", "devDependencies", "optionalDependencies")
                 for k, v in doc.get(section, {}).items()]
    require(items and len(items) == len(dict(items)))
    if aliases:
        require(path == PACKAGE_FILE)
        packages = {}
        for local, spec in items:
            if spec.startswith("npm:"):
                package, current = spec[4:].rsplit("@", 1)
                require(package != local)
            else:
                package, current = local, spec
            require(package not in packages)
            packages[package] = current
        return packages
    return dict(items)


def request(data, case, *, packages=None, inventory=None, aliases=False):
    require((packages is None) != (inventory is None))
    config = dict(case["config"])
    path = case["packageFile"] if "packageFile" in case else data["package_file"]
    q = dict(files={path: case["manifest"], "README.md": "untouched\n"},
             releases={}, time=dict(now=case["now"]))
    for name in declarations(case["manifest"], path, aliases=aliases):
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


def cycle(binary, q, source=None, *, aliases=False):
    path, manager = ((DENO_FILE, "deno") if DENO_FILE in q["files"] else (PACKAGE_FILE, "npm"))
    hashes = []

    def plan_and_patch():
        before = q["files"][path]
        pins = declarations(before, path, aliases=aliases)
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
        require(declarations(edit[path], path, aliases=aliases) == {**pins, **selected})
        return selected, edit[path]

    selected, after = plan_and_patch()
    prefixes = []
    if source is not None:
        # The CLI emits the edited requirement. A resolved newVersion
        # may have a different numeric floor from this newValue.
        ready = {d["packageName"]: u["value"] for d in source["first"]
                 for u in d["updates"] if not u["pending"]}
        require(len(ready) == len(source["edits"]) and ready == selected and after == source["after"])
        expected = {d["packageName"]: d["currentValue"] for d in source["replan"]}
        require(declarations(after, path, aliases=aliases) == expected)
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


def independent_request(data, members, **observations):
    # Supply the actual path and a single observation per registry
    # identity. A repeated name never gets a synthetic per-file key.
    pieces = [request(data, case, **observations) for case, _ in members]
    first, *others = pieces
    for piece in others:
        for key in ("config", "files", "releases", "time", "npm_packuments"):
            if key == "config":
                require(first[key] == piece[key])
                continue
            if key not in piece:
                continue
            for name, value in piece[key].items():
                if (key, name) == ("time", "published"):
                    for package, dates in value.items():
                        require(first[key][name].setdefault(package, dates) == dates)
                else:
                    require(first[key].setdefault(name, value) == value)
    return first


def independent_cycle(binary, q, members):
    paths = {path for path in q["files"] if path != "README.md"}
    hashes = []

    def plan_patch():
        before = {path: q["files"][path] for path in sorted(paths)}
        pins = {path: declarations(text, path) for path, text in before.items()}
        report, plan = command(binary, ["plan"], q)
        hashes.append(plan)
        require(report["schema"] == 1 and not report["warnings"] and not report.get("workspaces"))
        require(report["dependencies"] == sum(map(len, pins.values())))
        if not report["groups"]:
            return {}, before
        group, = report["groups"]
        selected = {}
        for job in group["jobs"]:
            directory = job["workspace"]
            path = PACKAGE_FILE if directory == "." else directory + "/" + PACKAGE_FILE
            require(path in paths and path not in selected and job["manager"] == "npm")
            changes = {}
            for update in job["updates"]:
                name = update["dep"]["name"]
                require(name not in changes and update["dep"] == dict(
                    file=path, manager="npm", datasource="npm", name=name, current=pins[path][name]))
                changes[name] = update["next"]
            require(changes and list(changes) == sorted(changes))
            selected[path] = changes
        require([job["workspace"] for job in group["jobs"]] ==
                sorted(str(Path(path).parent) for path in selected))
        require(selected and group["checked_files"] == sorted(selected))
        edited, patch = command(binary, ["patch", group["name"]], q)
        hashes.append(patch)
        require(list(edited) == sorted(selected))
        for path, changes in selected.items():
            require(edited[path] != before[path])
            require(declarations(edited[path], path) == {**pins[path], **changes})
        return selected, {**before, **edited}

    selected, after = plan_patch()
    prefixes = []
    if members:
        ready = {}
        steps = []
        require(paths == {case["packageFile"] for case, _ in members})
        for case, source in members:
            path = case["packageFile"]
            require(source["label"] == case["label"] and source["after"] == after[path])
            require(declarations(after[path], path) == {
                dep["packageName"]: dep["currentValue"] for dep in source["replan"]})
            require(all(u["pending"] for d in source["replan"] for u in d["updates"]))
            for step in source["edits"]:
                dep = source["first"][step["depIndex"]]
                update, = [u for u in dep["updates"] if not u["pending"]]
                require(dep["packageFile"] == path)
                name = dep["packageName"]
                ready.setdefault(path, {})[name] = update["value"]
                steps.append((path, name, step["after"]))
        require(ready == selected)
        for path, name, text in steps[:-1]:
            q["files"][path] = text
            del ready[path][name]
            if not ready[path]:
                del ready[path]
            remaining, finished = plan_patch()
            require(remaining == ready and finished == after)
            prefixes.append(remaining)
    q["files"].update(after)
    require(plan_patch() == ({}, after))
    return dict(selected=selected, remaining_after_prefixes=prefixes,
                after_sha256={path: sha(text.encode()) for path, text in after.items()},
                stdout_sha256=hashes)


def independent_compare(binary, previous, data, compact, full, inventories):
    by_label = {case["label"]: (case, row)
                for case, row in zip(data["cases"], data["observed"]["rows"], strict=True)}
    require(len(by_label) == 21 and data["snapshots"] == multi_snapshots(data["cases"]))
    rows = []
    commands = legacy = 0
    for snapshot in data["snapshots"]:
        members = [by_label[label] for label in snapshot["files"]]

        def run(tool, *, packages=None, inventory=None):
            def replay(parts):
                q = independent_request(data, parts, packages=packages, inventory=inventory)
                return independent_cycle(tool, q, parts if packages is not None else None)

            joined = replay(members)
            detached = {}
            for part in members:
                path = part[0]["packageFile"]
                one = replay([part])
                require(one["selected"].get(path) == joined["selected"].get(path))
                require(one["after_sha256"][path] == joined["after_sha256"][path])
                detached[path] = one["stdout_sha256"]
            return {**joined, "standalone_stdout_sha256": detached}

        def count(result):
            return len(result["stdout_sha256"]) + sum(map(len, result["standalone_stdout_sha256"].values()))

        actual = run(binary, packages=compact)
        commands += count(actual)
        pending = {case["packageFile"]: {d["packageName"]: u["version"]
                   for d in row["replan"] for u in d["updates"] if u["pending"]}
                   for case, row in members}
        result = dict(label=snapshot["label"], result=actual,
                      pending_source_versions={k: v for k, v in pending.items() if v})
        if full:
            require(run(binary, packages=full) == actual)
            result["original_body_unchanged"] = True
        if previous:
            old = run(previous, inventory=inventories)
            require(run(binary, inventory=inventories) == old)
            legacy += 2 * count(old)
            result.update(legacy_unchanged=True, legacy=old)
        rows.append(result)

    require([sum(map(len, r["result"]["selected"].values())) for r in rows] == [2,2,1,2,2,2,3,4,0])
    require([r["pending_source_versions"] for r in rows if r["pending_source_versions"]] == [
        {PACKAGE_FILE: {"coffeelint": "1.16.0"}, "tools/package.json": {"coffeelint": "1.16.0"}},
        {"apps/web/package.json": {SCOPED: "0.0.35"}},
    ])
    require(commands == 108)
    return dict(revision=REVISION, source_sha256=MULTI_SHA, rows=rows,
                binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                compact_commands=commands, full_commands=commands if full else 0,
                legacy_commands=legacy, inventory_commands=2 * len(inventories),
                paired_inventory=inventories, source_ready_update_differences=0,
                pending_reporting_checked=False, live_registry=False, tool_execution=False, stage=False)


def compare(binary, previous, root, *, owners=False, scoped=False, ranges=False,
            optional=False, deno=False, multi=False, aliases=False):
    flags = dict(owners=owners, scoped=scoped, ranges=ranges, optional=optional,
                 deno=deno, multi=multi, aliases=aliases)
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
    if multi:
        return independent_compare(binary, previous, data, compact, full, inventories)
    commands = legacy_commands = 0
    rows = []
    for case, source in zip(data["cases"], data["observed"]["rows"], strict=True):
        require(case["label"] == source["label"])

        def run(tool, *, packages=None, inventory=None):
            q = request(data, case, packages=packages, inventory=inventory, aliases=aliases)
            return cycle(tool, q, source if packages is not None else None, aliases=aliases)

        actual = run(binary, packages=compact)
        commands += len(actual["stdout_sha256"])
        pending = {d["packageName"]: u["version"] for d in source["replan"] for u in d["updates"]}
        row = dict(label=case["label"], result=actual, pending_source_versions=pending)
        if full:
            require(run(binary, packages=full) == actual)
            row["original_body_unchanged"] = True
        if previous:
            old = run(previous, inventory=inventories)
            require(run(binary, inventory=inventories) == old)
            legacy_commands += 2 * len(old["stdout_sha256"])
            row.update(legacy_unchanged=True, legacy=old)
        rows.append(row)
    sizes = [len(r["result"]["selected"]) for r in rows]
    pending = [r["pending_source_versions"] for r in rows if r["pending_source_versions"]]
    if aliases:
        require(len(rows) == 12 and commands == 38 and sizes == [1, 0, 1, 1, 1, 2, 3, 0, 0, 1, 0, 1])
        require(pending == [{SCOPED: "0.0.35"}] * 2)
        require([len(row["result"]["remaining_after_prefixes"]) for row in rows[5:7]] == [1, 2])
    elif deno:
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
    _, digest = selected_reference(owners, scoped, ranges, optional, deno, multi, aliases)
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
    profile.add_argument("--aliases", action="store_true", help="compare local and registry alias identities")
    profile.add_argument("--multi", action="store_true", help="compare independent npm manifests")
    args = cli.parse_args()
    previous = args.legacy_binary.resolve(strict=True) if args.legacy_binary else None
    root = args.reference_root.resolve(strict=True) if args.reference_root else None
    result = compare(args.binary.resolve(strict=True), previous, root,
                     owners=args.owners, scoped=args.scoped, ranges=args.ranges,
                     optional=args.optional, deno=args.deno, multi=args.multi, aliases=args.aliases)
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
