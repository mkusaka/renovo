"""Time reproducible public manifest plans without retaining planner output."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from benchmark import benchmark, wait_for_plan
from parallel_memory import observe
from scale_gate import concurrent_plans
from workspace_scale import OUTPUT_LIMIT
from public_corpus import read_files, probes
from compare import load


def snapshot_input(files, releases):
    return {"config": "{packageRules:[{matchManagers:['github-actions'],versioning:'loose'}]}",
            "files": {k: v for k, v in files.items() if k != "renovate.json5"}, "releases": releases}


def prepare(binary, files):
    snapshot = snapshot_input(files, {})
    with tempfile.TemporaryDirectory() as work:
        deps = subprocess.run([binary, "extract"], cwd=work, capture_output=True, env={},
                              input=json.dumps(snapshot).encode(), timeout=30, check=True)
    snapshot["releases"] = probes(json.loads(deps.stdout))
    return json.dumps(snapshot, sort_keys=True).encode()


def read_catalog(path, cases):
    limit = 16 << 20
    with path.open("rb") as stream:
        raw = stream.read(limit + 1)
    if len(raw) > limit:
        raise ValueError("frozen catalog exceeds limit")
    catalog = load(raw)
    if set(catalog) != {"schema", "projects"} or type(catalog["schema"]) is not int or catalog["schema"] != 1:
        raise ValueError("invalid frozen catalog schema")
    projects = catalog["projects"]
    if not isinstance(projects, dict) or projects.keys() != cases.keys():
        raise ValueError("frozen catalog project coverage mismatch")
    for entry in projects.values():
        if (not isinstance(entry, dict) or set(entry) != {"snapshot_sha256", "releases"}
                or not isinstance(entry["snapshot_sha256"], str)
                or not re.fullmatch(r"[0-9a-f]{64}", entry["snapshot_sha256"])):
            raise ValueError("invalid frozen catalog entry")
        releases = entry["releases"]
        if not isinstance(releases, dict):
            raise ValueError("invalid frozen releases")
        for key, versions in releases.items():
            datasource, _, package = key.partition(":")
            if (not datasource or not package or not isinstance(versions, list) or not versions
                    or any(not isinstance(version, str) or not version for version in versions)):
                raise ValueError("invalid frozen release entry")
    return projects


def frozen_snapshot(files, entry):
    data = json.dumps(snapshot_input(files, entry["releases"]), sort_keys=True).encode()
    if hashlib.sha256(data).hexdigest() != entry["snapshot_sha256"]:
        raise ValueError("frozen snapshot digest mismatch")
    return data


def launch_control():
    # A short-lived child exposes the inherited launch footprint on Linux.
    # Record it separately. RSS high-water marks are not additive.
    pid = os.posix_spawn("/bin/true", ["/bin/true"], {})
    _, status, usage = wait_for_plan(pid)
    if status:
        raise ValueError("launch control failed")
    return usage.ru_maxrss


def measure(binary, files, runs):
    return measure_snapshot(binary, prepare(binary, files), runs)


def measure_snapshot(binary, data, runs):
    control = launch_control()
    raw = benchmark(str(binary), data, runs, output_limit=OUTPUT_LIMIT)
    if raw["snapshot_sha256"] != hashlib.sha256(data).hexdigest() or len(raw["repeated"]) != runs:
        raise ValueError("inconsistent measurement")
    return dict(input_bytes=len(data), snapshot_sha256=raw["snapshot_sha256"],
                report_sha256=raw["report_sha256"], repeated_runs=runs,
                noop_child_peak_rss_kib=control, median_ns=raw["repeated_median_wall_ns"],
                peak_rss_kib=max(raw["first"]["child_max_rss_kib"], raw["repeated_peak_child_rss_kib"]),
                median_ms=round(raw["repeated_median_wall_ns"] / 1_000_000, 3))


def executable_version(info):
    return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, info.st_ctime_ns


def executable(path):
    binary = path.resolve(strict=True)
    with binary.open("rb") as stream:
        version = executable_version(os.fstat(stream.fileno()))
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
        verify_executable(binary, version)
        return binary, digest, version


def verify_executable(binary, version):
    if executable_version(binary.stat()) != version:
        raise ValueError("benchmark executable changed")


def matched(candidate, baseline, files, runs, baseline_first, *, frozen=None):
    # Alternate order across projects. Let both builds perform extraction
    # so different release catalogs cannot pass as comparable workloads.
    builds = (baseline, candidate) if baseline_first else (candidate, baseline)
    if frozen is None:
        rows = [measure(binary, files, runs) for binary in builds]
    else:
        rows = [measure_snapshot(binary, frozen, runs) for binary in builds]
    current, previous = reversed(rows) if baseline_first else rows
    for key in ("snapshot_sha256", "report_sha256", "input_bytes", "repeated_runs"):
        if current[key] != previous[key]:
            raise ValueError("unmatched public controls")
    return current, previous


def concurrent_input(binary, files, row):
    data = prepare(binary, files)
    if len(data) != row["input_bytes"] or hashlib.sha256(data).hexdigest() != row["snapshot_sha256"]:
        raise ValueError("public snapshot changed after serial measurement")
    return data, row["report_sha256"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--baseline", type=Path, help="trusted build for matched comparisons")
    parser.add_argument("--frozen-catalog", type=Path,
                        help="reviewed release catalogs and snapshot digests for every public project")
    parser.add_argument("--max-rss-growth-percent", type=int,
                        help="maximum permitted growth over the matched baseline peak")
    parser.add_argument("--max-median-growth-percent", type=int,
                        help="maximum permitted growth over the matched baseline median wall time")
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--max-rss-kib", type=int, required=True)
    parser.add_argument("--max-median-ms", type=int, required=True)
    parser.add_argument("--max-total-kib", type=int,
                        help="also repeat pairs of serial controls on four planners under this combined RSS cap")
    parser.add_argument("--observe-overlap", action="store_true",
                        help="sample overlapping RSS and PSS for pairs of serial controls on four planners")
    args = parser.parse_args()
    if args.max_total_kib is not None and args.max_total_kib <= 0:
        parser.error("Combined budget must be positive")
    if sys.platform != "linux" or min(args.runs, args.max_rss_kib, args.max_median_ms) < 1:
        parser.error("Linux and positive budgets required")
    growth = args.max_rss_growth_percent
    latency = args.max_median_growth_percent
    if latency is not None and (args.baseline is None or latency < 0):
        parser.error("Median growth needs a baseline and a nonnegative percentage")
    if growth is not None and (args.baseline is None or growth < 0):
        parser.error("RSS growth needs a baseline and a nonnegative percentage")
    try:
        cases = json.loads(Path("fixtures/public-corpus.json").read_bytes())
        catalog = read_catalog(args.frozen_catalog, cases) if args.frozen_catalog is not None else None
        binary, binary_sha256, binary_version = executable(args.binary)
        if args.baseline is not None:
            baseline, baseline_sha256, baseline_version = executable(args.baseline)
    except (OSError, RuntimeError, ValueError):
        parser.exit(1, "Benchmark inputs unavailable.\n")
    pending = None
    failed = 0
    for index, (name, case) in enumerate(cases.items()):
        try:
            files = read_files(args.root / name, case["files"])
            data = frozen_snapshot(files, catalog[name]) if catalog is not None else None
            if args.baseline is None:
                row = measure(binary, files, args.runs) if data is None else measure_snapshot(binary, data, args.runs)
            else:
                options = {} if data is None else {"frozen": data}
                row, previous = matched(binary, baseline, files, args.runs, index % 2 == 0, **options)
                row["baseline"] = dict(previous, binary_sha256=baseline_sha256)
                if growth is not None:
                    peak = previous["peak_rss_kib"]
                    failed += peak <= 0 or row["peak_rss_kib"] * 100 > peak * (100 + growth)
                if latency is not None:
                    median = previous["median_ns"]
                    failed += median <= 0 or row["median_ns"] * 100 > median * (100 + latency)
            row["binary_sha256"] = binary_sha256
            if args.max_total_kib is not None or args.observe_overlap:
                sample = concurrent_input(binary, files, row) if data is None else (data, row["report_sha256"])
                first_in_pair = index % 2 == 0
                if first_in_pair:
                    pending = sample
                # Keep inventory pairs fixed across failures and duplicate an odd tail.
                if pending is not None and (not first_in_pair or index == len(cases) - 1):
                    batch, pending = [pending, sample], None
                    input_hashes = [hashlib.sha256(data).hexdigest() for data, _ in batch]
                    if args.max_total_kib is not None:
                        row["concurrent"] = concurrent_plans(binary, batch, args.max_rss_kib,
                                                             max_total_kib=args.max_total_kib)
                        row["concurrent"]["input_sha256"] = input_hashes
                    if args.observe_overlap:
                        row["overlap"] = observe(binary, [
                            (data, bytes.fromhex(digest)) for data, digest in batch * 2
                        ])
                        row["overlap"]["input_sha256"] = input_hashes
            # Matching report bytes do not identify the builds that ran.
            verify_executable(binary, binary_version)
            if args.baseline is not None:
                verify_executable(baseline, baseline_version)
            # Never compare rounded presentation values against a hard budget.
            failed += (row["peak_rss_kib"] > args.max_rss_kib
                       or row["median_ns"] > args.max_median_ms * 1_000_000)
            print(name, json.dumps(row, sort_keys=True), flush=True)
        except (ValueError, OSError, KeyError, subprocess.SubprocessError):
            pending = None
            print(name, "benchmark failed")
            failed += 1
    return int(not cases or failed > 0)


if __name__ == "__main__":
    raise SystemExit(main())
