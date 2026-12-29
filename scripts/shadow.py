"""Verify read-only plans against a private reference corpus. Print only counters."""
import argparse
import hashlib
import json
import sys
from pathlib import Path

from benchmark import benchmark
from compare import load, normalize, require
from upstream import REVISION
import subprocess


def audit(data, reference, binary, runs, max_rss, max_wall_ms):
    require(reference["revision"] == REVISION)
    require(reference["snapshot_sha256"] == hashlib.sha256(data).hexdigest())
    expected = normalize(reference, reference=True)
    proc = subprocess.run([binary, "plan"], input=data, capture_output=True, timeout=60, check=True, env={})
    actual = normalize(load(proc.stdout), reference=False)
    measurement = benchmark(binary, data, runs)
    require(hashlib.sha256(proc.stdout).hexdigest() == measurement["report_sha256"])
    rss = max(measurement["first"]["child_max_rss_kib"], measurement["repeated_peak_child_rss_kib"])
    wall = measurement["repeated_median_wall_ns"] / 1_000_000
    return {
        "differences": sum((a-b).total() + (b-a).total() for a, b in zip(expected, actual)),
        "warnings": actual[1].total(),
        "peak_rss_kib": rss,
        "median_ms": round(wall, 3),
        "over_budget": rss > max_rss or wall > max_wall_ms,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--binary", default="target/release/renovo")
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--max-rss-kib", type=int, required=True)
    parser.add_argument("--max-median-ms", type=int, required=True)
    args = parser.parse_args()
    if sys.platform != "linux" or min(args.runs, args.max_rss_kib, args.max_median_ms) < 1:
        parser.error("Linux and positive budgets required")
    try:
        snapshots = sorted(args.directory.glob("*.snapshot.json"))
        references = {s.with_suffix("").with_suffix(".reference.json") for s in snapshots}
        require(snapshots and references == set(args.directory.glob("*.reference.json")))
        failed = 0
        for i, snapshot in enumerate(snapshots):
            ref = snapshot.with_suffix("").with_suffix(".reference.json")
            require(not snapshot.is_symlink() and not ref.is_symlink())
            require(snapshot.is_file() and ref.is_file())
            require(max(snapshot.stat().st_size, ref.stat().st_size) <= 16*1024*1024)
            result = audit(snapshot.read_bytes(), load(ref.read_bytes()), args.binary,
                           args.runs, args.max_rss_kib, args.max_median_ms)
            failed += int(bool(result["differences"] or result["warnings"] or result["over_budget"]))
            print(json.dumps({"case": i, **result}, sort_keys=True))
        return int(failed > 0)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.SubprocessError):
        print("Invalid shadow corpus or planner execution failed.", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
