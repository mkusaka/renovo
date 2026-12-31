"""Measure four distinct public manifests in a single concurrent planner batch.

Use stage_public.py to stage the manifests. Supply a reviewed schema 1
frozen catalog as accepted by public_performance.py, restricted to the four
projects below. Release lists are synthetic benchmark inputs, documented
from the reviewed baseline and frozen before candidate comparison. They do not represent a
current registry response. Both builds consume the same snapshot bytes.
"""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile

from benchmark import run_plan
from compare import load, normalize
from public_corpus import read_files
from public_performance import executable, frozen_snapshot, read_catalog, verify_executable
from scale_gate import concurrent_batch
from workspace_scale import OUTPUT_LIMIT


INVENTORY = Path(__file__).resolve().parents[1] / "fixtures/public-corpus.json"
PROJECTS = ("mcp-shell-server", "trending", "lunox", "sentry-ruby-issue-repro")


def snapshots(root, catalog):
    inventory = load(INVENTORY.read_bytes())
    projects = read_catalog(catalog, {name: inventory[name] for name in PROJECTS})
    return tuple(frozen_snapshot(read_files(root / name, inventory[name]["files"]), projects[name])
                 for name in PROJECTS)


def serial(binary, inputs, max_rss_kib, max_serial_ms):
    digests = []
    peaks = []
    times = []
    for data in inputs:
        with tempfile.TemporaryFile() as source:
            source.write(data)
            source.flush()
            metrics, raw = run_plan(str(binary), source, output_limit=OUTPUT_LIMIT)
        groups, warnings = normalize(load(raw), reference=False, require_checked_files=True)
        if not groups or warnings:
            raise ValueError("expected nonempty public plan without warnings")
        digests.append(hashlib.sha256(raw).hexdigest())
        peaks.append(metrics["child_max_rss_kib"])
        times.append(metrics["wall_ns"])
    if min(peaks) <= 0 or max(peaks) > max_rss_kib or min(times) <= 0 or max(times) > max_serial_ms * 1_000_000:
        raise ValueError("serial measurement outside budget")
    return digests, dict(peak_rss_kib=max(peaks), slowest_ms=round(max(times) / 1_000_000, 3))


def measure(root, catalog, binary, baseline, max_rss_kib, max_serial_ms, max_total_kib, *,
            max_concurrent_ms=None):
    if any(type(n) is not int or n <= 0 for n in (max_rss_kib, max_serial_ms, max_total_kib)):
        raise ValueError("invalid benchmark budget")
    if max_concurrent_ms is not None and (type(max_concurrent_ms) is not int or max_concurrent_ms <= 0):
        raise ValueError("invalid concurrent duration budget")
    inputs = snapshots(root, catalog)
    candidate, _, candidate_version = executable(binary)
    baseline, _, baseline_version = executable(baseline)
    before, baseline_serial = serial(baseline, inputs, max_rss_kib, max_serial_ms)
    after, candidate_serial = serial(candidate, inputs, max_rss_kib, max_serial_ms)
    if before != after:
        raise ValueError("unmatched public reports")
    workloads = list(zip(inputs, before, strict=True))

    def concurrent(target):
        row = concurrent_batch(target, workloads, max_rss_kib,
                               max_total_kib=max_total_kib, output_limit=OUTPUT_LIMIT,
                               max_concurrent_ms=max_concurrent_ms)
        return dict(peak_rss_kib=max(row["child_peaks_kib"]),
                    sum_child_peaks_kib=row["sum_child_peaks_kib"], slowest_ms=row["slowest_ms"])

    baseline_metrics = dict(serial=baseline_serial, concurrent=concurrent(baseline))
    candidate_metrics = dict(serial=candidate_serial, concurrent=concurrent(candidate))
    verify_executable(baseline, baseline_version)
    verify_executable(candidate, candidate_version)
    return dict(cases=len(inputs), baseline=baseline_metrics, candidate=candidate_metrics)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="staged public corpus")
    parser.add_argument("--frozen-catalog", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--max-rss-kib", type=int, required=True)
    parser.add_argument("--max-serial-ms", type=int, required=True)
    parser.add_argument("--max-total-kib", type=int, required=True)
    parser.add_argument("--max-concurrent-ms", type=int,
                        help="maximum observed wall time per concurrent planner child")
    args = parser.parse_args()
    if sys.platform != "linux":
        parser.error("requires Linux")
    try:
        result = measure(args.root, args.frozen_catalog, args.binary, args.baseline,
                         args.max_rss_kib, args.max_serial_ms, args.max_total_kib,
                         max_concurrent_ms=args.max_concurrent_ms)
    except (KeyError, OSError, RuntimeError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "Public mixed performance comparison failed.\n")
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
