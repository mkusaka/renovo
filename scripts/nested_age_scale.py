"""Check nested pnpm installed-age groups next to unrelated npm workspaces."""
import argparse
import json
from pathlib import Path
import subprocess
from time import perf_counter_ns

from age_migration_oracle import call
from compare import require
from pnpm_age_oracle import NOW, fixture


STANDALONE = 512
WORKSPACES = 32
MEMBERS = 8
AFFECTED_ROOT = "projects/workspace-17"
AFFECTED_PATH = AFFECTED_ROOT + "/packages/child-1/package.json"


def standalone_files():
    lock = fixture(pins={"package.json": "1.1.0"})["pnpm-lock.yaml"]
    files = {}
    for index in range(STANDALONE):
        directory = f"projects/standalone-{index:04}"
        files[directory + "/package.json"] = json.dumps({
            "name": f"standalone-{index}", "devDependencies": {"demo": "^1.0.0"},
        })
        files[directory + "/pnpm-lock.yaml"] = lock
    return files


def with_workspaces(files):
    result = files.copy()
    for index in range(WORKSPACES):
        directory = f"projects/workspace-{index:02}"
        result[directory + "/package.json"] = json.dumps({
            "name": f"workspace-{index}", "workspaces": ["packages/*"],
        })
        result[directory + "/package-lock.json"] = "{}"
        for member in range(MEMBERS):
            result[f"{directory}/packages/child-{member}/package.json"] = json.dumps({
                "name": f"workspace-{index}-child-{member}",
            })
    return result


def plan(binary, files, *, intentional=False):
    policy = {
        "rangeStrategy": "bump",
        "groupName": "recent",
        "packageRules": [
            {"matchPackageNames": ["demo"], "matchCurrentAge": ">= 1 day", "groupName": "aged"},
            {"matchPackageNames": ["other-tool"], "groupName": "other"},
        ],
    }
    releases = {"npm:demo": ["1.2.0"]}
    if intentional:
        releases["npm:other-tool"] = ["1.1.0"]
    request = dict(files=files, config=json.dumps(policy), releases=releases,
                   time={"now": NOW, "published": {"npm:demo": {
                       "1.0.0": NOW - 1, "1.1.0": NOW - 86400,
                   }}})
    start = perf_counter_ns()
    report = call(binary, ["plan"], request)
    require(not report["warnings"])
    return report, (perf_counter_ns() - start) // 1_000_000


def run(binary):
    files = standalone_files()
    baseline, standalone_ms = plan(binary, files)
    require(baseline["dependencies"] == STANDALONE and not baseline.get("workspaces"))
    aged, = baseline["groups"]
    paths = sorted(path for path in files if path.endswith("/package.json"))
    require(aged["name"] == "aged" and aged["checked_files"] == paths and len(aged["jobs"]) == STANDALONE)
    for job, path in zip(aged["jobs"], paths, strict=True):
        update, = job["updates"]
        require(update == dict(dep=dict(manager="npm", datasource="npm", name="demo",
                                        current="^1.0.0", file=path), next="^1.2.0"))

    mixed = with_workspaces(files)
    unrelated, unrelated_ms = plan(binary, mixed)
    require(unrelated["dependencies"] == STANDALONE and unrelated["groups"] == baseline["groups"])
    require(len(unrelated["workspaces"]) == WORKSPACES and all(
        len(owner["members"]) == MEMBERS and "shared_lock" not in owner
        for owner in unrelated["workspaces"]))

    mixed[AFFECTED_PATH] = json.dumps({
        "name": "workspace-17-child-1", "dependencies": {"other-tool": "1.0.0"},
    })
    changed, shared_ms = plan(binary, mixed, intentional=True)
    require(changed["dependencies"] == STANDALONE + 1 and len(changed["workspaces"]) == WORKSPACES)
    require([g for g in changed["groups"] if g["name"] == "aged"] == [aged])
    other, = [g for g in changed["groups"] if g["name"] != "aged"]
    require(other["name"] == "other" and other["checked_files"] == [AFFECTED_PATH])
    owner, = [w for w in changed["workspaces"] if "shared_lock" in w]
    require(owner["root"] == AFFECTED_ROOT and owner["shared_lock"] == dict(
        affected_groups={"other": [AFFECTED_PATH]}, conflicts=[],
        blockers=["shared_resolution_disabled"]))

    return dict(standalone=STANDALONE, unrelated_workspaces=WORKSPACES, workspace_members=WORKSPACES * MEMBERS,
                standalone_group_members=len(paths), explicit_shared_holds=1,
                elapsed_ms={"standalone": standalone_ms, "unrelated": unrelated_ms, "shared": shared_ms})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(run(args.binary.resolve(strict=True))))
    except (KeyError, OSError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "nested pnpm age scale comparison failed\n")
