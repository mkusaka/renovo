"""Read-only review of a native preview push or an independently reviewed dispatch."""
import argparse
import json
import re
import subprocess
import sys

from release_checks import completed_jobs, query, require, reviewed_repository
from verify_candidates import review_digest


WORKFLOW_ID = 472729722
BUILDS = ("build (x86_64, ubuntu-24.04)", "build (aarch64, ubuntu-24.04-arm)")
BUILD_STEPS = (
    "Run cargo fmt --all -- --check",
    "Run python3 -B scripts/dependency_review.py",
    "Run cargo clippy --workspace --locked --all-targets --all-features -- -D warnings",
    "Run cargo nextest run --locked --workspace --all-features",
    "Run python3 -B -m unittest discover -s scripts",
    "Verify packaged Linux executable",
    "Rehearse interrupted local preview replacement",
)
UPLOAD = "Run actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9"
ATTEST = "Run actions/attest-build-provenance@4d101475d8b20a2381f78447822ac1eab6504dd8"
DISPATCH = {
    **{job: (*BUILD_STEPS, UPLOAD) for job in BUILDS},
    "review": ("Confirm exact main revision and successful push checks",),
    "verify-pair": ("Verify both signed archives against the same clean source tree",),
}
for architecture in ("x86_64", "aarch64"):
    DISPATCH[f"attest ({architecture})"] = ("Run sha256sum -c SHA256SUMS", ATTEST)
    DISPATCH[f"verify ({architecture})"] = ("Bind the candidate to this main revision and signer",)


def audit(revision, run_id, *, summary=None, get=query):
    require(type(run_id) is int and 0 < run_id < 10**20)
    require(isinstance(revision, str) and re.fullmatch("(?:[0-9a-f]{40}|[0-9a-f]{64})", revision)
            and revision.strip("0"))
    event = "push" if summary is None else "workflow_dispatch"
    requirements = dict.fromkeys(BUILDS, BUILD_STEPS)
    if summary is not None:
        review_digest(summary, revision)
        signing = json.loads(summary.decode("utf-8"))["signing_run"]
        require(signing["id"] == run_id)
        requirements = DISPATCH

    def attempt():
        run = get(f"/actions/runs/{run_id}")
        require(isinstance(run, dict) and type(run.get("id")) is int and run["id"] == run_id
                and run.get("head_sha") == revision and run.get("head_branch") == "main"
                and run.get("event") == event and run.get("path") == ".github/workflows/candidate.yml"
                and type(run.get("workflow_id")) is int and run["workflow_id"] == WORKFLOW_ID
                and reviewed_repository(run.get("repository")) and reviewed_repository(run.get("head_repository"))
                and run.get("status") == "completed" and run.get("conclusion") == "success"
                and type(run.get("run_attempt")) is int and run["run_attempt"] > 0)
        return run["run_attempt"]

    selected = attempt()
    jobs = completed_jobs(get, run_id, requirements, revision, set(), selected, requirements=requirements)
    if summary is not None:
        for architecture in ("x86_64", "aarch64"):
            require(jobs[f"attest ({architecture})"][1] == signing["attempt"]
                    <= jobs[f"verify ({architecture})"][1] <= jobs["verify-pair"][1])
        require(max(jobs[name][1] for name in BUILDS) <= jobs["review"][1] <= signing["attempt"])
    require(attempt() == selected)
    return dict(revision=revision, event=event, run_id=run_id, attempt=selected,
                jobs={name: dict(id=row[0], attempt=row[1]) for name, row in jobs.items()})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("revision")
    parser.add_argument("run_id", type=int)
    parser.add_argument("--dispatch", action="store_true", help="require the reviewed verify-pair JSON on stdin")
    args = parser.parse_args()
    try:
        print(json.dumps(audit(args.revision, args.run_id,
                               summary=sys.stdin.buffer.read(4097) if args.dispatch else None), sort_keys=True))
    except (OSError, TypeError, ValueError, RecursionError, subprocess.SubprocessError):
        parser.exit(1, "Could not confirm candidate jobs for the requested event and revision.\n")
