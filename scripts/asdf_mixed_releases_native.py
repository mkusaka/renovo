"""Compare a grouped asdf plan with the three ordered original file edits.

Pages and legacy labels are two separate input modes. Old labels carry no
Node LTS or GitHub prerelease flags and may produce a missing-date warning.
"""
import argparse
from datetime import datetime
import json
from pathlib import Path

from compare import REVISION, load, require
from github_release_literal_native import command, sha

FIXTURE = Path(__file__).resolve().parents[1] / "fixtures/asdf-mixed-releases.reference.json"
SOURCE_SHA = "568705952d864b80a3f257827e17d9b344d1665c1337660cf102d7700ce8c143"


def request(data, case, row, *, observed):
    require(case["label"] == row["label"])
    now = data["now"]
    path = data["package_file"]
    q = dict(files={path: case["manifest"], "README.md": "unchanged\n"},
             config=json.dumps(case["config"], sort_keys=True), releases={}, time=dict(now=now))
    if observed:
        pages = {}
        for repo, nodes in case["pages"].items():
            pages["github-releases:" + repo] = dict(
                observed_at=now, query=row["source"][repo]["query"],
                payload=dict(pageInfo=dict(hasNextPage=False, endCursor=None), nodes=nodes))
        q.update(node_index=dict(data["node_index"], observed_at=now), github_release_pages=pages)
    else:
        q["time"]["published"] = {}
        for dep in row["first"]:
            repo = dep["packageName"]
            key = dep["datasource"] + ":" + repo
            labels = []
            dates = {}
            # Match the prior label-only request format. The GitHub
            # release extractor strips v, the Node inventory retains it.
            for release in row["source"][repo]["raw"]["releases"]:
                version = release["version"]
                if dep["datasource"] == "github-releases":
                    if not version.startswith("v"):
                        continue
                    version = version[1:]
                labels.append(version)
                if release["releaseTimestamp"] is not None:
                    dates[version] = int(datetime.fromisoformat(release["releaseTimestamp"]).timestamp())
            q["releases"][key] = labels
            q["time"]["published"][key] = dates
    return q


def cycle(binary, data, case, row, *, observed):
    q = request(data, case, row, observed=observed)
    path = data["package_file"]
    first, before = command(binary, ["plan"], q)
    require(first["schema"] == 1 and first["dependencies"] == 3)
    result = dict(selected={}, warnings=first["warnings"], stdout_sha256=[before])
    if first["warnings"]:
        # A missing publication date is real in the six-row Node fixture.
        # Keep the old-wire warning and outcome instead of inventing a date.
        require(not observed and row["label"] == "age")
        require(first["warnings"] == ["node-version:node: missing release timestamp"])
        if not first["groups"]:
            return result
    group, = first["groups"]
    job, = group["jobs"]
    require(job["manager"] == "asdf" and group["checked_files"] == [path])
    original = {d["packageName"]: d for d in row["first"]}
    require(len(original) == 3)
    expected = case["manifest"]
    for change in job["updates"]:
        repo = change["dep"]["name"]
        dep = original[repo]
        require(repo not in result["selected"])
        require(change["dep"] == dict(file=path, manager="asdf", name=repo,
                                      datasource=dep["datasource"], current=dep["currentValue"]))
        result["selected"][repo] = change["next"]
        if observed:
            ready, = dep["updates"]
            require(not ready["pending"] and ready["value"] == change["next"])
        expected = expected.replace(dep["currentValue"], change["next"])
    if observed:
        require(len(result["selected"]) == 3 and expected == row["edits"][-1])
    edit, patch = command(binary, ["patch", group["name"]], q)
    require(edit == {path: expected})
    q["files"].update(edit)
    second, fresh = command(binary, ["plan"], q)
    require(second["dependencies"] == 3)
    if observed:
        require(not second["groups"] and not second["warnings"])
    result.update(literal_sha256=sha(edit[path].encode()), replan_warnings=second["warnings"],
                  remaining_ready=len(second["groups"]), stdout_sha256=[before, patch, fresh])
    return result


def compare(binary, previous):
    raw = FIXTURE.read_bytes()
    require(sha(raw) == SOURCE_SHA)
    source = load(raw)
    require(source["revision"] == REVISION and source["observed"]["pages"] == 24)
    require(not any(source[k] for k in ("live_registry", "project_code", "tool_execution", "stage")))
    results = []
    legacy_count = 0
    for case, row in zip(source["cases"], source["observed"]["rows"], strict=True):
        actual = cycle(binary, source, case, row, observed=True)
        pending = []
        for dep in row["replan"]:
            require(actual["selected"][dep["packageName"]] == dep["currentValue"])
            for update in dep["updates"]:
                require(update["pending"] is True)
                pending.append(dict(repo=dep["packageName"], value=update["value"]))
        record = dict(label=case["label"], result=actual, pending_source_versions=pending)
        if previous:
            legacy = cycle(previous, source, case, row, observed=False)
            current = cycle(binary, source, case, row, observed=False)
            require(legacy == current)
            record.update(legacy_unchanged=True, legacy=legacy)
            legacy_count += len(current["stdout_sha256"]) * 2
        results.append(record)
    require(len(results) == 4)
    require([u for row in results for u in row["pending_source_versions"]]
            == [dict(repo="gruntwork-io/terragrunt", value="0.43.4")])
    return dict(schema=1, revision=REVISION, source_sha256=SOURCE_SHA,
                binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                new_page_commands=3 * len(results), legacy_wire_commands=legacy_count,
                source_ready_update_differences=0, rows=results, pending_reporting_checked=False,
                live_registry=False, tool_execution=False, stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--binary", type=Path, required=True)
    cli.add_argument("--legacy-binary", type=Path)
    args = cli.parse_args()
    prior = args.legacy_binary.resolve(strict=True) if args.legacy_binary else None
    print(json.dumps(compare(args.binary.resolve(strict=True), prior), indent=2))


if __name__ == "__main__":
    main()
