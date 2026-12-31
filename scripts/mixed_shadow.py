"""Replay ordered shadow pairs in batches of four with independent report checks."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

from compare import load, require
from parallel_memory import NoOverlappingSample, observe
from public_performance import executable, verify_executable
from rollout_shadow import PUBLIC_SHADOW_PIN, bind, corpus, inspect, inventory
from scale_gate import concurrent_batch
from shadow import OUTPUT_LIMIT, audit_with_digest


def measure(directory, binary, approved, max_rss, max_wall, max_total, *,
            observe_overlap=False, allow_missing_overlap=False):
    require(all(type(n) is int and n > 0 for n in (max_rss, max_wall, max_total)))
    report, pins = inventory(directory, max_rss, max_wall)
    require(report["sha256"] == approved and len(pins) >= 4 and len(pins) % 4 == 0)
    target, _, version = executable(binary)
    peak = total = slowest = 0
    batch = []
    batches_sampled = complete_sweeps = sampled_rss = sampled_pss = 0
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
            if observe_overlap:
                try:
                    observed = observe(target, [(data, bytes.fromhex(digest)) for data, digest in batch],
                                       output_limit=OUTPUT_LIMIT)
                except NoOverlappingSample:
                    if not allow_missing_overlap:
                        raise
                else:
                    batches_sampled += 1
                    complete_sweeps += observed["complete_sweeps"]
                    sampled_rss = max(sampled_rss, observed["sampled_peak_sum_rss_kib"])
                    sampled_pss = max(sampled_pss, observed["sampled_peak_sum_pss_kib"])
            batch = []
    require(not batch and inspect(directory, max_rss, max_wall) == report)
    verify_executable(target, version)
    result = dict(cases=len(pins), batches=len(pins) // 4, peak_rss_kib=peak,
                  peak_sum_kib=total, slowest_ms=slowest)
    if observe_overlap:
        overlap = dict(batches_sampled=batches_sampled, complete_sweeps=complete_sweeps)
        if complete_sweeps:
            overlap.update(sampled_peak_sum_rss_kib=sampled_rss,
                           sampled_peak_sum_pss_kib=sampled_pss)
        result["overlap"] = overlap
    return result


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
    overlap = parser.add_mutually_exclusive_group()
    overlap.add_argument("--observe-overlap", action="store_true",
                         help="require a complete Linux overlap sample in each batch")
    overlap.add_argument("--observe-overlap-if-available", action="store_true",
                         help="report Linux overlap samples when available")
    args = parser.parse_args()
    try:
        require(sys.platform == "linux")
        print(json.dumps(measure(args.directory, args.binary, args.approved, args.max_rss_kib,
                                 args.max_median_ms, args.max_total_kib,
                                 observe_overlap=args.observe_overlap or args.observe_overlap_if_available,
                                 allow_missing_overlap=args.observe_overlap_if_available), sort_keys=True))
        return 0
    except (OSError, ValueError, KeyError, TypeError, RuntimeError, subprocess.SubprocessError):
        print("Mixed shadow replay failed", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
