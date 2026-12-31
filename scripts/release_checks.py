"""Require completed main checks for the exact reviewed revision before signing."""
import json
import os
import re
import subprocess
import sys

REPO = "mkusaka/renovo"
# Recreating a repository or workflow under the same name requires review.
REPO_ID = 1516288288
WORKFLOW_IDS = {"ci.yml": 472677535, "reference.yml": 472745028}
REQUIRED = {
    "ci.yml": ("test", "scm-observation"),
    "reference.yml": ("verify", "compare", "coverage", "fuzz"),
}


# Job conclusions alone cannot distinguish executed checks from skipped
# steps. Pin the checks required for promotion independently of action SHAs.
REQUIRED_STEPS = {
    "test": (
        "Run cargo fmt --all -- --check",
        "Run bash verification/retry_replay.sh",
        "Run python3 -B scripts/dependency_review.py",
        "Run cargo clippy --locked --workspace --all-targets --all-features -- -D warnings",
        "Run cargo nextest run --locked --workspace --all-features",
        "Run cargo test --locked --workspace --doc",
        "Run cargo build --locked --bin renovo",
        "Build a path-remapped preview",
        "Rehearse interrupted local preview replacement",
        "Run python3 -B -m unittest discover -s scripts",
        "Run python3 -B scripts/mutate_budget.py",
        "Run python3 -B scripts/mutate_dispatch.py",
        "Run python3 -B scripts/mutate_output.py",
        "Run python3 -B scripts/shadow.py fixtures/oracle --max-rss-kib 65536 --max-median-ms 2000",
        "Run python3 -B scripts/scale_gate.py",
        "Run python3 -B scripts/policy_scale.py",
        "Run target/release/renovo plan < fixtures/mixed.json",
        "Run target/release/renovo plan < fixtures/provider-matrix.json > /dev/null",
        "Run cargo check --manifest-path fuzz/Cargo.toml --locked --bins",
        "Run cargo test --locked --lib loopback_metadata_auth_and_redirect_denial -- --ignored",
        "Run cargo test --locked --test paired -- --ignored",
        "Verify rootless sandbox with an offline image",
        "Verify networkless worker separation with fixture and loopback TLS brokers",
        "Generate lockfiles in separate offline npm, Cargo and Bundler workers",
    ),
    "scm-observation": ("Verify remote snapshot and incomplete-group hold",),
    "compare": (
        "Compare verified NuGet leaf updates with offline restores",
        "Compare verified NuGet graph updates with offline restores",
        "Compare reviewed npm lock-only artifacts with fixed npm",
        "Compare reviewed Go leaf checksums with the fixed Go SDK",
        "Compare reviewed Terraform mirror locks with the fixed Terraform CLI",
        "Compare reviewed Pip and uv artifacts with fixed offline tools",
        "Compare reviewed Cargo owner locks with the official offline toolchain",
        "Measure accepted and rejected provider inventories",
        "Rehearse private workers and lost publication responses with synthetic tools",
        "Run cargo test --locked --test lookup_matrix live_public_picocolors_metadata -- --ignored",
        "Plan a public dependency from a reviewed permit",
        "Observe two public npm dependency updates without writing",
        "Compare trusted public npm metadata with the recorded lock",
        "Regenerate frozen npm workspace links offline",
        "Compare pinned Renovate and replay public snapshots",
    ),
    "verify": (
        "Check FIFO order and capacity models",
        "Verify scheduler and permit accounting",
        "Verify the preallocated two-job dispatcher",
        "Verify budget and lifecycle specifications with Verus",
        "Explore concurrent scheduler refund histories with Loom",
        "Check production scheduler and policy contracts with Miri",
    ),
    "coverage": ("Record aggregate coverage without source paths",),
    "fuzz": ("Run a bounded synthetic manifest campaign",),
}


def require(ok):
    if not ok:
        raise ValueError()


def unique_object(pairs):
    obj = dict(pairs)
    require(len(obj) == len(pairs))
    return obj


def invalid_constant(_):
    raise ValueError()


def query(endpoint):
    response = subprocess.run(
        ["gh", "api", "--hostname", "github.com", "--method", "GET", "repos/" + REPO + endpoint],
        capture_output=True, check=True, stdin=subprocess.DEVNULL, timeout=30)
    return json.loads(response.stdout.decode("utf-8"), object_pairs_hook=unique_object,
                      parse_constant=invalid_constant)


def check_steps(name, steps, requirements=REQUIRED_STEPS):
    required = requirements[name]
    require(isinstance(steps, list))
    found = {}
    numbers = set()
    for step in steps:
        require(isinstance(step, dict) and isinstance(step.get("name"), str)
                and type(step.get("number")) is int and step["number"] > 0 and step["number"] not in numbers)
        numbers.add(step["number"])
        label = step["name"]
        if label in required:
            require(label not in found and step.get("status") == "completed" and step.get("conclusion") == "success")
            found[label] = step["number"]
    # API array order can vary. Step numbers preserve execution order.
    require(tuple(sorted(found, key=found.get)) == required)


def completed_jobs(get, run_id, names, revision, seen, attempt, *, requirements=REQUIRED_STEPS):
    result = get(f"/actions/runs/{run_id}/jobs?filter=latest&per_page=100")
    require(isinstance(result, dict) and type(result.get("total_count")) is int)
    rows = result.get("jobs")
    require(isinstance(rows, list) and len(rows) == result["total_count"] <= 100)
    found = {}
    for row in rows:
        require(isinstance(row, dict) and type(row.get("run_id")) is int and row["run_id"] == run_id
                and row.get("head_sha") == revision
                and type(row.get("run_attempt")) is int and 0 < row["run_attempt"] <= attempt
                and type(row.get("id")) is int and row["id"] > 0 and row["id"] not in seen
                and isinstance(row.get("name"), str) and row["name"])
        seen.add(row["id"])
        name = row["name"]
        if name in names:
            require(name not in found and row.get("status") == "completed" and row.get("conclusion") == "success")
            check_steps(name, row.get("steps"), requirements)
            found[name] = row["id"], row["run_attempt"]
    require(set(found) == set(names))
    # A successful partial rerun can retain earlier passes, but a stale
    # job listing can predate the selected attempt entirely. The optional
    # schedule-only job cannot confirm a rerun of these push checks.
    require(any(job_attempt == attempt for _, job_attempt in found.values()))
    return found


def reviewed_repository(value):
    return (isinstance(value, dict) and type(value.get("id")) is int
            and value["id"] == REPO_ID and value.get("full_name") == REPO)


def successful_runs(revision, get):
    reports = {}
    # Run numbers are scoped to a workflow. A run ID identifies one run
    # across the repository, including previous unsuccessful runs.
    seen_ids = set()
    for filename in REQUIRED:
        result = get(f"/actions/workflows/{filename}/runs?branch=main&event=push&head_sha={revision}&per_page=100")
        require(isinstance(result, dict) and type(result.get("total_count")) is int)
        runs = result.get("workflow_runs")
        require(isinstance(runs, list) and 0 < len(runs) == result["total_count"] <= 100)
        for run in runs:
            require(isinstance(run, dict) and run.get("head_sha") == revision and
                    run.get("event") == "push" and run.get("head_branch") == "main" and
                    reviewed_repository(run.get("repository")) and reviewed_repository(run.get("head_repository")) and
                    type(run.get("workflow_id")) is int and run["workflow_id"] == WORKFLOW_IDS[filename] and
                    run.get("path") == ".github/workflows/" + filename and
                    type(run.get("run_number")) is int and run["run_number"] > 0 and
                    type(run.get("id")) is int and run["id"] > 0 and run["id"] not in seen_ids)
            seen_ids.add(run["id"])
        require(len({r["run_number"] for r in runs}) == len(runs))
        latest = max(runs, key=lambda r: r["run_number"])
        require(latest.get("status") == "completed" and latest.get("conclusion") == "success")
        attempt = latest.get("run_attempt")
        require(type(attempt) is int and attempt > 0)
        reports[filename] = latest["id"], latest["run_number"], attempt
    return reports


def check(revision, get=query):
    require(isinstance(revision, str) and re.fullmatch("(?:[0-9a-f]{40}|[0-9a-f]{64})", revision)
            and revision.strip("0"))
    selected = successful_runs(revision, get)
    reports = {name: run[0] for name, run in selected.items()}
    job_ids = set()
    observations = {name: completed_jobs(get, run_id, REQUIRED[name], revision, job_ids, selected[name][2])
                    for name, run_id in reports.items()}
    # A rerun keeps the same run ID, run number and revision. Recheck
    # selection after job reads so a changed attempt invalidates the scan.
    require(successful_runs(revision, get) == selected)
    main = get("/git/ref/heads/main")
    require(isinstance(main, dict) and main.get("ref") == "refs/heads/main" and
            isinstance(main.get("object"), dict) and main["object"].get("type") == "commit" and
            main["object"].get("sha") == revision)
    def project(index):
        return {workflow: {name: row[index] for name, row in results.items()}
                for workflow, results in observations.items()}

    return {"revision": revision, "runs": reports, "jobs": project(0),
            "run_attempts": {name: run[2] for name, run in selected.items()},
            "job_attempts": project(1)}


if __name__ == "__main__":
    try:
        require(os.environ["GITHUB_REPOSITORY"] == REPO and os.environ["GITHUB_REF"] == "refs/heads/main")
        print(json.dumps(check(os.environ["GITHUB_SHA"]), sort_keys=True))
    except (KeyError, ValueError, TypeError, OSError, RecursionError, subprocess.SubprocessError):
        sys.exit("Main revision or required workflow results could not be confirmed")
