"""Time reproducible public manifest plans without retaining planner output."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from benchmark import benchmark, wait_for_plan
from public_corpus import read_files, probes


def prepare(binary, files):
    snapshot = {"config": "{packageRules:[{matchManagers:['github-actions'],versioning:'loose'}]}",
                "files": {k: v for k, v in files.items() if k != "renovate.json5"}, "releases": {}}
    with tempfile.TemporaryDirectory() as work:
        deps = subprocess.run([binary, "extract"], cwd=work, capture_output=True, env={},
                              input=json.dumps(snapshot).encode(), timeout=30, check=True)
    snapshot["releases"] = probes(json.loads(deps.stdout))
    return json.dumps(snapshot, sort_keys=True).encode()


def launch_control():
    # A short-lived child exposes the inherited launch footprint on Linux.
    # Record it separately. RSS high-water marks are not additive.
    pid = os.posix_spawn("/bin/true", ["/bin/true"], {})
    _, status, usage = wait_for_plan(pid)
    if status:
        raise ValueError("launch control failed")
    return usage.ru_maxrss


def measure(binary, files, runs):
    data = prepare(binary, files)
    control = launch_control()
    raw = benchmark(str(binary), data, runs)
    if raw["snapshot_sha256"] != hashlib.sha256(data).hexdigest() or len(raw["repeated"]) != runs:
        raise ValueError("inconsistent measurement")
    return dict(input_bytes=len(data), snapshot_sha256=raw["snapshot_sha256"],
                report_sha256=raw["report_sha256"], repeated_runs=runs,
                noop_child_peak_rss_kib=control, median_ns=raw["repeated_median_wall_ns"],
                peak_rss_kib=max(raw["first"]["child_max_rss_kib"], raw["repeated_peak_child_rss_kib"]),
                median_ms=round(raw["repeated_median_wall_ns"] / 1_000_000, 3))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--max-rss-kib", type=int, required=True)
    parser.add_argument("--max-median-ms", type=int, required=True)
    args = parser.parse_args()
    if sys.platform != "linux" or min(args.runs, args.max_rss_kib, args.max_median_ms) < 1:
        parser.error("Linux and positive budgets required")
    try:
        cases = json.loads(Path("fixtures/public-corpus.json").read_bytes())
        binary = args.binary.resolve(strict=True)
        with binary.open("rb") as stream:
            binary_sha256 = hashlib.file_digest(stream, "sha256").hexdigest()
    except (OSError, RuntimeError, ValueError):
        parser.exit(1, "Benchmark inputs unavailable.\n")
    failed = 0
    for name, case in cases.items():
        try:
            row = measure(binary, read_files(args.root / name, case["files"]), args.runs)
            row["binary_sha256"] = binary_sha256
            # Never compare rounded presentation values against a hard budget.
            failed += (row["peak_rss_kib"] > args.max_rss_kib
                       or row["median_ns"] > args.max_median_ms * 1_000_000)
            print(name, json.dumps(row, sort_keys=True), flush=True)
        except (ValueError, OSError, KeyError, subprocess.SubprocessError):
            print(name, "benchmark failed")
            failed += 1
    return int(not cases or failed > 0)


if __name__ == "__main__":
    raise SystemExit(main())
