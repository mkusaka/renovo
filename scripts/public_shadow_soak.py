"""Repeat the approved public shadow audit without emitting case contents."""
import argparse
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import sys
import time

from compare import load, require
from public_performance import executable, launch_control, verify_executable
from rollout_shadow import PUBLIC_SHADOW_LIMITS, PUBLIC_SHADOW_PIN, bind, corpus, inventory
from shadow import audit_with_digest


def stats(values):
    return dict(min=min(values), median=median(values), max=max(values))


def descriptor_count():
    return len(os.listdir("/proc/self/fd"))


def parent_rss():
    for line in Path("/proc/self/status").read_text().splitlines():
        if line.startswith("VmRSS:"):
            return int(line.split()[1])
    raise ValueError("missing parent RSS")


def soak(directory, binary, passes=30, interval_seconds=20):
    require(type(passes) is int and 1 <= passes <= 60)
    require(type(interval_seconds) is int and 1 <= interval_seconds <= 60)
    target, binary_digest, version = executable(binary)
    approval, pins = inventory(directory, *PUBLIC_SHADOW_LIMITS)
    require(approval == dict(cases=16, sha256=PUBLIC_SHADOW_PIN))
    descriptors = descriptor_count()
    elapsed, child_rss, wall, floors, parent = [], [], [], [], []
    expected = None
    start = next_start = time.monotonic()
    for _ in range(passes):
        time.sleep(max(0, next_start - time.monotonic()))
        at = time.monotonic()
        next_start = at + interval_seconds
        verify_executable(target, version)
        require(inventory(directory, *PUBLIC_SHADOW_LIMITS)[0] == approval)
        digests = []
        for (data, reference), pin in zip(corpus(directory), pins, strict=True):
            require(bind(data, reference) == pin)
            row, digest = audit_with_digest(data, load(reference), str(target), 3, *PUBLIC_SHADOW_LIMITS)
            require(not row["differences"] and not row["warnings"] and not row["over_budget"])
            digests.append(digest)
            child_rss.append(row["peak_rss_kib"])
            wall.append(row["median_ms"])
        require(expected is None or expected == digests)
        expected = digests
        require(inventory(directory, *PUBLIC_SHADOW_LIMITS)[0] == approval)
        verify_executable(target, version)
        floors.append(launch_control())
        parent.append(parent_rss())
        require(descriptor_count() == descriptors)
        elapsed.append(round((time.monotonic() - at) * 1000, 3))
    time.sleep(max(0, next_start - time.monotonic()))
    require(descriptor_count() == descriptors)
    return dict(binary_sha256=binary_digest, corpus_sha256=approval["sha256"],
                passes=passes, cases=len(child_rss), errors=0, descriptors=descriptors,
                descriptor_delta=0, pass_ms=stats(elapsed), child_peak_rss_kib=stats(child_rss),
                case_median_ms=stats(wall), launch_control_rss_kib=stats(floors),
                parent_rss_kib=stats(parent), elapsed_seconds=round(time.monotonic() - start, 3))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--passes", type=int, default=30, choices=range(1, 61), metavar="1..60")
    parser.add_argument("--interval-seconds", type=int, default=20, choices=range(1, 61), metavar="1..60")
    args = parser.parse_args()
    if sys.platform != "linux":
        parser.error("requires Linux")
    try:
        report = soak(args.directory, args.binary, args.passes, args.interval_seconds)
    except (KeyError, OSError, RuntimeError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "Public shadow soak failed.\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
