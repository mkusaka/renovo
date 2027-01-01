"""Check ordinary plan, patch, and fresh replan against the fixed source witness.

The comparator never calls a registry, runs a project or invokes a branch
command. A previous CLI is optional for the separate old-wire comparison.
"""
import argparse
from datetime import datetime
import hashlib
import json
from pathlib import Path
import subprocess

from compare import REVISION, load, require

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/github-release-literals.reference.json"
SOURCE_SHA = "45681d84aa11fba8bffaae5be9985774e1540648ee38fc69810ffbd21f6ecbd9"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def command(binary, args, request):
    proc = subprocess.run([binary, *args], input=json.dumps(request).encode(),
                          capture_output=True, timeout=20, check=True, env={})
    require(not proc.stderr)
    return load(proc.stdout), sha(proc.stdout)


def page_request(case, row, now):
    require(case["label"] == row["label"])
    key = "github-releases:" + case["packageName"]
    return dict(
        files={case["packageFile"]: case["manifest"], "README.md": "unchanged\n"},
        releases={}, time=dict(now=now),
        config=json.dumps(case["config"], sort_keys=True),
        github_release_pages={key: dict(
            observed_at=now, query=row["source"]["query"],
            payload=dict(pageInfo=dict(hasNextPage=False, endCursor=None), nodes=case["nodes"]))})


def labels(case, row, now):
    # An old label-only snapshot has no source prerelease field. Preserve
    # that behavior rather than inferring parity from prefiltered catalogs.
    request = page_request(case, row, now)
    (key,) = request.pop("github_release_pages")
    published = {
        r["version"][1:]: int(datetime.fromisoformat(r["releaseTimestamp"]).timestamp())
        for r in row["source"]["raw"]["releases"] if r["version"].startswith("v")
    }
    request["releases"][key] = list(published)
    request["time"]["published"] = {key: published}
    return request


def cycle(binary, case, request):
    first, plan_sha = command(binary, ["plan"], request)
    require(first["schema"] == 1 and first["dependencies"] == 1 and not first["warnings"])
    (group,) = first["groups"]
    (job,) = group["jobs"]
    (update,) = job["updates"]
    path = case["packageFile"]
    require(group["checked_files"] == [path] and job["manager"] == case["manager"])
    require(update["dep"]["file"] == path and update["dep"]["manager"] == case["manager"])
    require(update["dep"]["name"] == case["packageName"])
    require(update["dep"]["datasource"] == "github-releases")
    edited, patch_sha = command(binary, ["patch", group["name"]], request)
    require(list(edited) == [path])
    request["files"].update(edited)
    replan, after_sha = command(binary, ["plan"], request)
    require(replan["dependencies"] == 1 and replan["groups"] == [] and not replan["warnings"])
    return dict(current=update["dep"]["current"], selected=update["next"], edited=edited[path],
                stdout_sha256=[plan_sha, patch_sha, after_sha])


def replay(binary, previous):
    data = REFERENCE.read_bytes()
    require(sha(data) == SOURCE_SHA)
    source = load(data)
    require(source["revision"] == REVISION and not source["live_registry"])
    now = source["now"]
    results = []
    for case, row in zip(source["synthetic_release_cases"], source["observed"]["rows"], strict=True):
        actual = cycle(binary, case, page_request(case, row, now))
        (ready,) = row["first"]["updates"]
        require(ready["pending"] is False and actual["current"] == row["first"]["currentValue"])
        require(actual["selected"] == ready["value"] == row["replan"]["currentValue"])
        require(actual["edited"] == row["edited"])
        require(all(u["pending"] is True for u in row["replan"]["updates"]))
        item = dict(label=case["label"], selected=actual["selected"],
                    literal_sha256=sha(actual["edited"].encode()),
                    pending_source_versions=[u["value"] for u in row["replan"]["updates"]],
                    stdout_sha256=actual["stdout_sha256"])
        if previous is not None:
            before = cycle(previous, case, labels(case, row, now))
            after = cycle(binary, case, labels(case, row, now))
            require(before == after)
            item.update(legacy_selected=before["selected"], legacy_unchanged=True,
                        legacy_stdout_sha256=before["stdout_sha256"])
        results.append(item)
    require(len(results) == 12)
    require(sum(bool(r["pending_source_versions"]) for r in results) == 3)
    if previous is not None:
        require([r["label"] for r in results if r["legacy_selected"] != r["selected"]]
                == [r["label"] for r in results if r["label"].endswith("/source_prerelease")])
    return dict(schema=1, revision=REVISION, source_sha256=SOURCE_SHA,
                binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                new_page_commands=3 * len(results),
                legacy_wire_commands=6 * len(results) if previous else 0,
                synthetic_release_cases=results, source_ready_update_differences=0,
                pending_reporting_checked=False, live_registry=False, remote_stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", required=True, type=Path)
    cli.add_argument("--legacy-binary", type=Path)
    args = cli.parse_args()
    previous = args.legacy_binary.resolve(strict=True) if args.legacy_binary else None
    print(json.dumps(replay(args.binary.resolve(strict=True), previous), indent=2))


if __name__ == "__main__":
    main()
