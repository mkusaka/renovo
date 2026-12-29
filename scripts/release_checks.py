"""Require completed main checks for the exact reviewed revision before signing."""
import json
import os
import re
import subprocess
import sys

REPO = "mkusaka/renovo"
REQUIRED = ("ci.yml", "reference.yml")


def require(ok):
    if not ok:
        raise ValueError()


def query(endpoint):
    response = subprocess.run(
        ["gh", "api", "--hostname", "github.com", "--method", "GET", "repos/" + REPO + endpoint],
        capture_output=True, check=True, stdin=subprocess.DEVNULL, timeout=30)
    return json.loads(response.stdout)


def check(revision, get=query):
    require(re.fullmatch("(?:[0-9a-f]{40}|[0-9a-f]{64})", revision) and revision.strip("0"))
    reports = {}
    for filename in REQUIRED:
        result = get(f"/actions/workflows/{filename}/runs?branch=main&event=push&head_sha={revision}&per_page=100")
        runs = result["workflow_runs"]
        require(isinstance(runs, list) and 0 < len(runs) == result["total_count"] <= 100)
        for run in runs:
            require(run["head_sha"] == revision and run["event"] == "push" and
                    run["head_branch"] == "main" and run["repository"]["full_name"] == REPO and
                    run["path"] == ".github/workflows/" + filename and
                    type(run["run_number"]) is int and run["run_number"] > 0)
        require(len({r["run_number"] for r in runs}) == len(runs))
        latest = max(runs, key=lambda r: r["run_number"])
        require(latest["status"] == "completed" and latest["conclusion"] == "success" and
                type(latest["id"]) is int and latest["id"] > 0)
        reports[filename] = latest["id"]
    main = get("/git/ref/heads/main")
    require(main["ref"] == "refs/heads/main" and main["object"]["type"] == "commit" and
            main["object"]["sha"] == revision)
    return {"revision": revision, "runs": reports}


if __name__ == "__main__":
    try:
        require(os.environ["GITHUB_REPOSITORY"] == REPO and os.environ["GITHUB_REF"] == "refs/heads/main")
        print(json.dumps(check(os.environ["GITHUB_SHA"]), sort_keys=True))
    except (KeyError, ValueError, TypeError, OSError, subprocess.SubprocessError):
        sys.exit("Main revision or required workflow results could not be confirmed")
