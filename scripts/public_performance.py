"""Time reproducible public manifest plans without retaining planner output."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from benchmark import benchmark
from public_corpus import read_files, probes


def measure(binary, files, runs):
    snapshot = {"config": "{packageRules:[{matchManagers:['github-actions'],versioning:'loose'}]}",
                "files": {k: v for k, v in files.items() if k != "renovate.json5"}, "releases": {}}
    with tempfile.TemporaryDirectory() as work:
        deps = subprocess.run([binary, "extract"], cwd=work, capture_output=True, env={},
                              input=json.dumps(snapshot).encode(), timeout=30, check=True)
    snapshot["releases"] = probes(json.loads(deps.stdout))
    data = json.dumps(snapshot, sort_keys=True).encode()
    raw = benchmark(str(binary), data, runs)
    return dict(input_bytes=len(data),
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
    cases = json.loads(Path("fixtures/public-corpus.json").read_bytes())
    binary = args.binary.resolve(strict=True)
    failed = 0
    for name, case in cases.items():
        try:
            row = measure(binary, read_files(args.root / name, case["files"]), args.runs)
            failed += row["peak_rss_kib"] > args.max_rss_kib or row["median_ms"] > args.max_median_ms
            print(name, json.dumps(row, sort_keys=True), flush=True)
        except (ValueError, OSError, KeyError, subprocess.SubprocessError):
            print(name, "benchmark failed")
            failed += 1
    return int(not cases or failed > 0)


if __name__ == "__main__":
    raise SystemExit(main())
