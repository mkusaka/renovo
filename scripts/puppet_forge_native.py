"""Compare ordinary Puppetfile planning with the pinned Forge observation.

The module page, mirror inventory and previous label-only wire are
distinct inputs. None of these reads contact a live Forge service.
"""
import argparse
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require
from github_release_literal_native import command, sha
from puppet_forge_source import (
    ARCHIVE_SHA, FILE, NODE_SHA, PACKAGE, REGISTRY, URL, archive, check, published, ready,
)

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/puppet-forge.reference.json"
SOURCE_SHA = "39b4adb06812bffbd81361862aa04d9ef89dfa9ce0d97f77a051b6833db7f37f"


def request(case, page, *, legacy):
    q = dict(files={FILE: case["manifest"]}, releases={}, time=dict(now=case["now"]),
             config=json.dumps(case["config"], sort_keys=True))
    if legacy:
        key = "puppet-forge:" + PACKAGE
        dates = {r["version"]: int(published(r["created_at"]).timestamp()) for r in page["releases"]}
        q["releases"][key] = sorted(dates)
        q["time"]["published"] = {key: dates}
    else:
        query = dict(packageName=PACKAGE, registryUrl=REGISTRY, url=URL)
        q["puppet_forge"] = dict(observed_at=case["now"], query=query, body=page)
    return q


def inventories(binary, page):
    # The existing generic inventory expects a mirror's results list,
    # not the module envelope used in this ordinary supplied input.
    labels = sorted(r["version"] for r in page["releases"])
    body = dict(results=[dict(module=dict(slug=PACKAGE), version=v) for v in labels])
    results = {}
    for operation in ("releases-for", "releases-for-plan"):
        p = subprocess.run([binary, operation, "puppet-forge", PACKAGE], env={},
                           input=json.dumps(body).encode(), check=True, capture_output=True, timeout=20)
        require(not p.stderr and json.loads(p.stdout) == labels)
        results[operation] = sha(p.stdout)
    return results


def cycle(binary, case, page, *, legacy=False):
    q = request(case, page, legacy=legacy)
    plan, first = command(binary, ["plan"], q)
    require(plan["schema"] == 1 and plan["dependencies"] == 1 and not plan["warnings"])
    output = [first]
    selected = None
    if plan["groups"]:
        (group,) = plan["groups"]
        (job,) = group["jobs"]
        (change,) = job["updates"]
        require(group["checked_files"] == [FILE] and job["manager"] == "puppet")
        require(change["dep"] == dict(file=FILE, manager="puppet", datasource="puppet-forge",
                                      name=PACKAGE, current=case["current"]))
        selected = change["next"]
        edit, patch = command(binary, ["patch", group["name"]], q)
        require(list(edit) == [FILE] and edit[FILE] != case["manifest"])
        q["files"].update(edit)
        output.append(patch)
    second, fresh = command(binary, ["plan"], q)
    require(second["dependencies"] == 1 and not second["groups"] and not second["warnings"])
    output.append(fresh)
    return dict(selected=selected, after=q["files"][FILE], stdout_sha256=output)


def compare(binary, previous, root):
    raw = REFERENCE.read_bytes()
    require(sha(raw) == SOURCE_SHA)
    data = load(raw)
    require(data["schema"] == 1 and data["revision"] == REVISION and data["node_sha256"] == NODE_SHA)
    require(data["upstream_body_sha256"] == ARCHIVE_SHA and data["registry"] == REGISTRY)
    require(data["package_name"] == PACKAGE and data["url"] == URL and data["file"] == FILE)
    require(data["synthetic_manifests"] and not any(data[k] for k in
            ("live_registry", "project_code", "tool_execution", "artifact_download", "lock_worker", "stage")))
    page = archive(root)
    check(page, data["cases"], data["observed"])
    paired = None
    if previous:
        paired = inventories(previous, page)
        require(inventories(binary, page) == paired)
    results = []
    commands = legacy_commands = 0
    for case, source in zip(data["cases"], data["observed"]["rows"], strict=True):
        actual = cycle(binary, case, page)
        commands += len(actual["stdout_sha256"])
        require([u["version"] for u in ready(source["first"])] ==
                ([] if actual["selected"] is None else [actual["selected"]]))
        require(actual["after"] == source["after"] and not ready(source["replan"]))
        pending = [u["version"] for u in source["replan"]["updates"] if u["pending"]]
        row = dict(label=case["label"], result=actual, pending_source_versions=pending)
        if previous:
            old = cycle(previous, case, page, legacy=True)
            require(cycle(binary, case, page, legacy=True) == old)
            legacy_commands += 2 * len(old["stdout_sha256"])
            row.update(legacy=old, legacy_unchanged=True)
        results.append(row)
    require(len(results) == 6 and commands == 16)
    require([v for r in results for v in r["pending_source_versions"]] == ["7.0.0"] * 2)
    return dict(schema=1, revision=REVISION, source_sha256=SOURCE_SHA,
                upstream_body_sha256=ARCHIVE_SHA, binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                full_commands=commands, legacy_commands=legacy_commands,
                inventory_commands=2 * len(paired or []), paired_inventory=paired,
                source_ready_update_differences=0, rows=results, pending_reporting_checked=False,
                synthetic_manifests=True, live_registry=False, tool_execution=False,
                project_code=False, artifact_download=False, lock_worker=False, stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", type=Path, required=True)
    cli.add_argument("--legacy-binary", type=Path)
    cli.add_argument("--reference-root", type=Path, required=True)
    args = cli.parse_args()
    print(json.dumps(compare(args.binary.resolve(),
                             args.legacy_binary.resolve() if args.legacy_binary else None,
                             args.reference_root.resolve()), indent=2))


if __name__ == "__main__":
    main()
