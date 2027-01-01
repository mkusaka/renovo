"""Replay the setup action runtime pages against the ordinary CLI only.

The tag remains a separate observed input. The regression lane passes
the original unfiltered, non-draft release labels, including both builds.
"""
import argparse
from datetime import datetime
import json
from pathlib import Path

from compare import REVISION, load, require
from github_release_literal_native import command, sha

FIXTURE = Path(__file__).resolve().parents[1] / "fixtures/actions-runtime-pages.reference.json"
SOURCE_SHA = "72809ef793dc3e7d6eac2f6742038d9b3311a8ba85a67d45b88699bb67eb79d1"


def request(case, row, path, now, *, page):
    tag, runtime = row["first"]["declarations"]
    require(case["label"] == row["label"] and case["packageName"] == runtime["packageName"])
    # Precisely the observed tag in both lanes; do not silently hide its
    # declaration. The explicit loose mode admits a one-component tag.
    rules = [dict(matchDatasources=["github-tags"], versioning="loose")]
    if case["config"]:
        rules.append(dict(case["config"], matchDatasources=["github-releases"]))
    tag_key = "github-tags:" + tag["packageName"]
    key = "github-releases:" + runtime["packageName"]
    q = dict(files={path: case["manifest"], "README.md": "unchanged\n"},
             config=json.dumps(dict(packageRules=rules), sort_keys=True),
             releases={tag_key: [tag["currentValue"]]}, time=dict(now=now))
    if page:
        q["github_release_pages"] = {key: dict(
            observed_at=now, query=row["source"]["query"],
            payload=dict(pageInfo=dict(hasNextPage=False, endCursor=None), nodes=case["nodes"]))}
    else:
        published = {
            r["version"]: int(datetime.fromisoformat(
                r["releaseTimestamp"].replace("Z", "+00:00")).timestamp())
            for r in row["source"]["raw"]["releases"]
        }
        require(len(published) == 6)
        q["releases"][key] = list(published)
        q["time"]["published"] = {key: published}
    return q


def cycle(binary, q, path, row):
    first, before_sha = command(binary, ["plan"], q)
    require(first["schema"] == 1 and first["dependencies"] == 2 and not first["warnings"])
    group, = first["groups"]
    job, = group["jobs"]
    update, = job["updates"]
    tag, runtime = row["first"]["declarations"]
    require(group["checked_files"] == [path] and job["manager"] == "github-actions")
    require(update["dep"] == dict(manager="github-actions", file=path,
                                  datasource="github-releases", name=runtime["packageName"],
                                  current=runtime["currentValue"]))
    edited, patch_sha = command(binary, ["patch", group["name"]], q)
    require(list(edited) == [path])
    require(edited[path] == q["files"][path].replace(runtime["currentValue"], update["next"]))
    require("uses: " + tag["packageName"] + "@" + tag["currentValue"] in edited[path])
    q["files"].update(edited)
    again, after_sha = command(binary, ["plan"], q)
    require(again["dependencies"] == 2 and not again["warnings"] and not again["groups"])
    return dict(selected=update["next"], literal_sha256=sha(edited[path].encode()),
                stdout_sha256=[before_sha, patch_sha, after_sha])


def compare(binary, previous):
    raw = FIXTURE.read_bytes()
    require(sha(raw) == SOURCE_SHA)
    source = load(raw)
    require(source["revision"] == REVISION and source["observed"]["pages"] == 24)
    require(not any(source[k] for k in ("workflow_execution", "tag_lookup", "live_registry", "stage")))
    path, now = source["package_file"], source["now"]
    rows = []
    for case, row in zip(source["synthetic_cases"], source["observed"]["rows"], strict=True):
        actual = cycle(binary, request(case, row, path, now, page=True), path, row)
        ready, = row["first"]["updates"]
        tag, revised = row["replan"]["declarations"]
        require(tag == row["first"]["declarations"][0])
        require(not ready["pending"] and ready["value"] == actual["selected"] == revised["currentValue"])
        require(actual["literal_sha256"] == sha(row["edited"].encode()))
        later = row["replan"]["updates"]
        require(all(u["pending"] for u in later) and [u["value"] for u in later] == ready["waiting"])
        result = dict(label=case["label"], action=tag["packageName"], action_tag=tag["currentValue"],
                      result=actual, pending_source_versions=ready["waiting"])
        if previous:
            old = cycle(previous, request(case, row, path, now, page=False), path, row)
            current = cycle(binary, request(case, row, path, now, page=False), path, row)
            require(old == current)
            result.update(legacy=old, legacy_unchanged=True)
        rows.append(result)
    require(len(rows) == 12 and sum(bool(r["pending_source_versions"]) for r in rows) == 3)
    return dict(schema=1, revision=REVISION, source_sha256=SOURCE_SHA,
                binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                new_page_commands=3 * len(rows), legacy_wire_commands=6 * len(rows) if previous else 0,
                source_ready_update_differences=0, rows=rows, pending_reporting_checked=False,
                tag_lookup=False, live_registry=False, workflow_execution=False, stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", type=Path, required=True)
    cli.add_argument("--legacy-binary", type=Path)
    args = cli.parse_args()
    prior = args.legacy_binary.resolve(strict=True) if args.legacy_binary else None
    print(json.dumps(compare(args.binary.resolve(strict=True), prior), indent=2))


if __name__ == "__main__":
    main()
