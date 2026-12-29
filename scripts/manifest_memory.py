"""Compare CLI planning on large independent npm manifests within one group."""
import argparse
import json
from pathlib import Path
import sys

import statistics
import subprocess
import tempfile

from benchmark import invoke
from compare import require
from scale import fixture


def workload():
    snapshot = json.loads(fixture(192))
    for key, text in snapshot["files"].items():
        obj = json.loads(text)
        obj["description"] = "a" * 65536
        snapshot["files"][key] = json.dumps(obj)
    raw = json.dumps(snapshot, separators=(",", ":")).encode()
    require(len(raw) < 16*1024*1024)
    return raw


def worker(before, after, repeats):
    # No fixture generation in the process whose child RSS we measure.
    # Run in alternating order and bind every sample to identical stdout.
    samples = [[], []]
    digest = None
    for index in range(repeats + 1):
        for which in ((0, 1) if index % 2 == 0 else (1, 0)):
            metrics, observed = invoke((before, after)[which], sys.stdin.buffer)
            require(digest is None or digest == observed)
            digest = observed
            samples[which].append(metrics)
    return {"report_sha256": digest,
            "peak_kib": [max(r["child_max_rss_kib"] for r in side) for side in samples],
            "median_ms": [round(statistics.median(r["wall_ns"] for r in side[1:]) / 1e6, 2)
                          for side in samples]}


def measure(before, after, repeats):
    data = workload()
    with tempfile.TemporaryFile() as snapshot:
        snapshot.write(data)
        snapshot.seek(0)
        child = subprocess.run([sys.executable, "-B", __file__, before, after,
                                "--runs", str(repeats), "--worker"], stdin=snapshot,
                               capture_output=True, check=True, timeout=130*(1+repeats))
    return {"bytes": len(data), "manifests": 192, "repeats": repeats, **json.loads(child.stdout)}


def gate(report):
    require(report["report_sha256"] == "4b1869e938fe918568cf46f867f48c8491946cfaa0b7f973425acceaf6d553d9")
    require(len(report["peak_kib"]) == len(report["median_ms"]) == 2)
    require(all(0 < rss <= 65536 for rss in report["peak_kib"]))
    require(all(0 < wall <= 5000 for wall in report["median_ms"]))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--worker", action="store_true", help=argparse.SUPPRESS)
    parser.add_argument("--gate", action="store_true")
    args = parser.parse_args()
    if sys.platform != "linux" or not 1 <= args.runs <= 100:
        parser.error("requires Linux and 1 to 100 runs")
    try:
        profile = worker if args.worker else measure
        report = profile(str(args.before.resolve()), str(args.after.resolve()), args.runs)
        print(json.dumps(report))
        if args.gate:
            gate(report)
    except (ValueError, OSError, KeyError, TypeError, subprocess.SubprocessError):
        parser.exit(1, "Manifest profile failed or plans changed\n")
