"""Replay ordered shadow pairs in batches of four with independent report checks."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

from compare import load, require
from public_performance import executable, verify_executable
from rollout_shadow import PUBLIC_SHADOW_PIN, bind, corpus, inspect, inventory
from scale_gate import concurrent_batch
from shadow import OUTPUT_LIMIT, audit_with_digest


def measure(directory, binary, approved, max_rss, max_wall, max_total):
    require(all(type(n) is int and n > 0 for n in (max_rss, max_wall, max_total)))
    report, pins = inventory(directory, max_rss, max_wall)
    require(report["sha256"] == approved and len(pins) >= 4 and len(pins) % 4 == 0)
    target, _, version = executable(binary)
    peak = total = slowest = 0
    batch = []
    for (data, reference), pin in zip(corpus(directory), pins, strict=True):
        require(bind(data, reference) == pin)
        result, digest = audit_with_digest(data, load(reference), str(target), 3, max_rss, max_wall)
        require(result["differences"] == result["warnings"] == 0 and not result["over_budget"])
        batch.append((data, digest))
        del reference, data
        if len(batch) == 4:
            row = concurrent_batch(str(target), batch, max_rss, max_total_kib=max_total,
                                   output_limit=OUTPUT_LIMIT)
            peak = max(peak, *row["child_peaks_kib"])
            total = max(total, row["sum_child_peaks_kib"])
            slowest = max(slowest, row["slowest_ms"])
            batch = []
    require(not batch and inspect(directory, max_rss, max_wall) == report)
    verify_executable(target, version)
    return dict(cases=len(pins), batches=len(pins) // 4, peak_rss_kib=peak,
                peak_sum_kib=total, slowest_ms=slowest)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--binary", required=True, type=Path)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--approved")
    source.add_argument("--public-npm", action="store_const", dest="approved", const=PUBLIC_SHADOW_PIN)
    parser.add_argument("--max-rss-kib", required=True, type=int)
    parser.add_argument("--max-median-ms", required=True, type=int)
    parser.add_argument("--max-total-kib", required=True, type=int)
    args = parser.parse_args()
    try:
        require(sys.platform == "linux")
        print(json.dumps(measure(args.directory, args.binary, args.approved, args.max_rss_kib,
                                 args.max_median_ms, args.max_total_kib), sort_keys=True))
        return 0
    except (OSError, ValueError, KeyError, TypeError, RuntimeError, subprocess.SubprocessError):
        print("Mixed shadow replay failed", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
