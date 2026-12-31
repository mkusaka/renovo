"""Verify read-only plans against a reviewed reference corpus. Print only counters."""
import argparse
import errno
import hashlib
import json
import sys
import subprocess
import tempfile
from pathlib import Path

from benchmark import benchmark, run_plan
from compare import load, normalize, require
from upstream import REVISION


OUTPUT_LIMIT = 16 << 20


def audit_with_digest(data, reference, binary, runs, max_rss, max_wall_ms, *, max_total_kib=None,
                      observe_overlap=False, allow_missing_overlap=False):
    """Return counters and the exact planner report digest for internal consumers."""
    require(reference["revision"] == REVISION)
    require(reference["snapshot_sha256"] == hashlib.sha256(data).hexdigest())
    expected = normalize(reference, reference=True)
    del reference
    with tempfile.TemporaryFile() as snapshot:
        snapshot.write(data)
        snapshot.flush()
        validation, output = run_plan(binary, snapshot, output_limit=OUTPUT_LIMIT)
    actual = normalize(load(output), reference=False, require_checked_files=True)
    digest = hashlib.sha256(output).hexdigest()
    differences = sum((a-b).total() + (b-a).total() for a, b in zip(expected, actual))
    warnings = actual[1].total()
    del output, expected, actual
    measurement = benchmark(binary, data, runs, output_limit=OUTPUT_LIMIT)
    require(digest == measurement["report_sha256"])
    rss = max(validation["child_max_rss_kib"], measurement["first"]["child_max_rss_kib"],
              measurement["repeated_peak_child_rss_kib"])
    wall = measurement["repeated_median_wall_ns"] / 1_000_000
    result = {
        "differences": differences,
        "warnings": warnings,
        "peak_rss_kib": rss,
        "median_ms": round(wall, 3),
        "over_budget": rss > max_rss or wall > max_wall_ms,
    }

    # The activation-only bundle leaves both standalone observations disabled.
    if max_total_kib is not None:
        require(type(max_total_kib) is int and max_total_kib > 0)
    if differences or warnings or result["over_budget"]:
        return result, digest
    if max_total_kib is not None:
        from scale_gate import MemoryBudgetExceeded, concurrent_plans
        try:
            result["concurrent"] = concurrent_plans(
                binary, [(data, digest)] * 2, max_rss, max_total_kib=max_total_kib,
                output_limit=OUTPUT_LIMIT)
        except MemoryBudgetExceeded:
            result["over_budget"] = True
    if observe_overlap and not result["over_budget"]:
        from parallel_memory import NoOverlappingSample, observe
        executable = Path(binary).resolve(strict=True)
        try:
            result["overlap"] = observe(executable, [(data, bytes.fromhex(digest))] * 4,
                                        output_limit=OUTPUT_LIMIT)
        except NoOverlappingSample:
            if not allow_missing_overlap:
                raise
            result["overlap"] = {"complete_sweeps": 0}
    return result, digest


def audit(data, reference, binary, runs, max_rss, max_wall_ms, *, max_total_kib=None,
          observe_overlap=False, allow_missing_overlap=False):
    result, _ = audit_with_digest(
        data, reference, binary, runs, max_rss, max_wall_ms,
        max_total_kib=max_total_kib, observe_overlap=observe_overlap,
        allow_missing_overlap=allow_missing_overlap)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--binary", default="target/release/renovo")
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--max-rss-kib", type=int, required=True)
    parser.add_argument("--max-median-ms", type=int, required=True)
    parser.add_argument("--max-total-kib", type=int,
                        help="also repeat each accepted case across four simultaneous planners")
    overlap = parser.add_mutually_exclusive_group()
    overlap.add_argument("--observe-overlap", action="store_true",
                         help="require overlapping RSS and PSS samples for four copies of each accepted case")
    overlap.add_argument("--observe-overlap-if-available", action="store_true",
                         help="sample overlap but accept matching reports with no complete sweep")
    args = parser.parse_args()
    if args.max_total_kib is not None and args.max_total_kib < 1:
        parser.error("Combined budget must be positive")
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
                           args.runs, args.max_rss_kib, args.max_median_ms,
                           max_total_kib=args.max_total_kib,
                           observe_overlap=args.observe_overlap or args.observe_overlap_if_available,
                           allow_missing_overlap=args.observe_overlap_if_available)
            failed += int(bool(result["differences"] or result["warnings"] or result["over_budget"]))
            print(json.dumps({"case": i, **result}, sort_keys=True))
        return int(failed > 0)
    except (OSError, ValueError, KeyError, TypeError, RuntimeError, subprocess.SubprocessError) as error:
        reason = "Invalid shadow corpus or planner execution failed."
        if isinstance(error, OSError):
            reason = {
                errno.ENOSPC: "Shadow storage exhausted.",
                errno.EDQUOT: "Shadow storage quota exceeded.",
                errno.EFBIG: "Shadow file size limit exceeded.",
            }.get(error.errno, reason)
        print(reason, file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
