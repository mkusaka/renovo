"""Replay historical dependency PR shapes and a public GitLab API example offline."""
import argparse
from copy import deepcopy
import json
import os
from pathlib import Path
import re
import subprocess

from compare import load, require
import public_gitlab

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures"
REPOSITORY = "mkusaka/eslint-plugin-with-tsc-error"
# Two successive merges used the same branch name. Pin each object and
# both tips separately even if the reference is reused again.
BRANCH = "renovate/all-minor-patch"
RECEIPTS = {
    4: (512338179, "df71714fcfee19c4da36401dc0c78099f97ca3d1", "2a132b93b3776938d0b638005c994c317b1836f4"),
    5: (515285081, "b9fae8199a67fcec1a615ae0baf2f034e1c0c01b", "2ac7e67355aa731a9d85a1e727d4d4773cd43e0a"),
}
SHAPE = {"state": "closed", "merged": True, "draft": False, "mergeable": None,
         "mergeable_state": "unknown", "auto_merge": None}


def get(suffix):
    # Public fixtures only. No inherited GitHub client credentials or redirects.
    env = {k: os.environ[k] for k in ("HTTPS_PROXY", "https_proxy", "SSL_CERT_FILE")
           if k in os.environ}
    url = "https://api.github.com/repos/" + REPOSITORY + suffix
    proc = subprocess.run(["/usr/bin/curl", "-q", "--silent", "--globoff",
                           "--proto", "=https", "--max-time", "20", "--max-redirs", "0",
                           "--max-filesize", "1048576", "--write-out", "%{http_code}", url],
                          capture_output=True, check=True, env=env, timeout=25)
    require(proc.stdout.endswith(b"200") and len(proc.stdout) <= 1048579)
    return json.loads(proc.stdout[:-3])


def observed(number, merge):
    path = f"/pulls/{number}"
    pull = get(path)
    require(pull["number"] == number and pull["merge_commit_sha"] == merge)
    for tip in ("base", "head"):
        require(pull[tip]["repo"]["private"] is False)
        require(pull[tip]["repo"]["full_name"] == REPOSITORY)
        require(re.fullmatch("[a-f0-9]{40}", pull[tip]["sha"]))
    require(pull["base"]["ref"] == "main" and pull["head"]["ref"] == BRANCH)
    require((pull["id"], pull["base"]["sha"], pull["head"]["sha"]) == RECEIPTS[number])
    require({k: pull[k] for k in SHAPE} == SHAPE)
    reviews = get(path + "/reviews?per_page=100&page=1")
    runs = get("/commits/" + pull["head"]["sha"] +
               "/check-runs?filter=latest&per_page=100&page=1")
    require(reviews == [] and runs["total_count"] == 0 and runs["check_runs"] == [])
    return pull, reviews, runs


def check(binary, snapshot, status):
    result = subprocess.run([binary, "github-lifecycle"], env={}, timeout=10, check=True,
                            input=json.dumps(snapshot).encode(), capture_output=True)
    scope = snapshot["expected"]
    require(result.stderr == b"" and load(result.stdout) == {
        "repository_id": scope["repository_id"], "number": scope["number"],
        "expected_base": scope["base_sha"], "expected_head": scope["head"], "status": status,
    })


def identity_controls(snapshot):
    """Vary one projected fact at a time while retaining the successful checks."""
    source = snapshot["observed"]
    before, after = source["before"], source["after"]
    require(before["id"] == after["id"] and type(before["id"]) is int and before["id"] > 0)
    require(source["review_pages"][0][0]["user"]["type"] == "User")

    moved = deepcopy(snapshot)
    moved["observed"]["after"]["id"] += 1
    yield moved, "hold_changed"
    automated = deepcopy(snapshot)
    automated["observed"]["review_pages"][0][0]["user"]["type"] = "Bot"
    yield automated, "hold_reviews"
    for field, value in (("merged_by", {"id": 11}), ("merged_at", "2025-01-01T00:00:00Z"),
                         ("closed_at", "2025-01-01T00:00:00Z")):
        closed = deepcopy(snapshot)
        for side in ("before", "after"):
            closed["observed"][side][field] = value
        yield closed, "hold_pull_request"

    test_merge = deepcopy(snapshot)
    for side in ("before", "after"):
        test_merge["observed"][side]["merge_commit_sha"] = "d" * 40
    yield test_merge, "checks_passed"
    legacy = deepcopy(snapshot)
    for side in ("before", "after"):
        del legacy["observed"][side]["id"]
    del legacy["observed"]["review_pages"][0][0]["user"]["type"]
    yield legacy, "checks_passed"


def receipt_controls(snapshot):
    """Isolate a reused ref by changing only pull identities on synthetic evidence."""
    previous, current = RECEIPTS[4][0], RECEIPTS[5][0]
    require(previous != current)
    scoped = deepcopy(snapshot)
    for scope in (scoped["expected"], scoped["approval"]["scope"], scoped["observed"]["scope"]):
        scope["pull_id"] = current
    for side in ("before", "after"):
        scoped["observed"][side]["id"] = current
    yield scoped, "checks_passed"
    stale = deepcopy(scoped)
    stale["approval"]["scope"]["pull_id"] = previous
    yield stale, "hold_approval"
    moved = deepcopy(scoped)
    for side in ("before", "after"):
        moved["observed"][side]["id"] = previous
    yield moved, "hold_changed"


def replay(binary, refresh):
    snapshot = load((FIXTURES / "github-lifecycle.json").read_bytes())
    data = snapshot["observed"]
    check(binary, snapshot, "checks_passed")
    for changed, status in identity_controls(snapshot):
        check(binary, changed, status)
    for changed, status in receipt_controls(snapshot):
        check(binary, changed, status)
    # Preserve the synthetic ledger and PR identities to isolate the state gate.
    for key in ("before", "after"):
        data[key].update(SHAPE)
    data.update(review_pages=[[]], runs={"total_count": 0, "check_runs": []})
    check(binary, snapshot, "hold_pull_request")
    print("synthetic control: checks_passed, projected closed state: hold_pull_request")
    print("GitLab API example and synthetic controls:", public_gitlab.replay(binary))
    print("GitLab status replay controls:", public_gitlab.replay_status(binary))
    if refresh:
        history = load((FIXTURES / "public-history-npm.json").read_bytes())
        require(history["repository"] == REPOSITORY)
        for number in (4, 5):
            merge = history["cases"][f"eslint-pr{number}"]["merge"]
            pull, reviews, runs = observed(number, merge)
            # One real GET reused twice for offline replay. No temporal inference.
            data.update(before=pull, after=pull, review_pages=[reviews], runs=runs)
            check(binary, snapshot, "hold_changed")
        print("two public merged PRs against unrelated synthetic ledger: hold_changed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--refresh", action="store_true", help="six anonymous GitHub GETs")
    args = parser.parse_args()
    try:
        replay(args.binary.resolve(strict=True), args.refresh)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        print("lifecycle replay unavailable or mismatched")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

