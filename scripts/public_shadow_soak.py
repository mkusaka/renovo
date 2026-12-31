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


MAX_PASSES = 1440


def stats(values):
    return dict(min=min(values), median=median(values), max=max(values))


def descriptor_count():
    return len(os.listdir("/proc/self/fd"))


def parent_memory():
    values = {}
    for line in Path("/proc/self/status").read_text().splitlines():
        key, _, value = line.partition(":")
        if key in ("VmRSS", "VmHWM"):
            number, unit = value.split()
            require(unit == "kB" and int(number) > 0)
            values[key] = int(number)
    require(set(values) == {"VmRSS", "VmHWM"})
    return values["VmRSS"], values["VmHWM"]


def require_no_children():
    # This single-process CLI owns its direct children. WNOWAIT ensures
    # the observation cannot mask a leaked child by inadvertently reaping it.
    try:
        os.waitid(os.P_ALL, 0, os.WEXITED | os.WNOHANG | os.WNOWAIT)
    except ChildProcessError:
        return
    raise ValueError("remaining direct child")


def soak(directory, binary, passes=30, interval_seconds=20, *, max_parent_rss_kib=None):
    require(type(passes) is int and 1 <= passes <= MAX_PASSES)
    require(type(interval_seconds) is int and 1 <= interval_seconds <= 60)
    require(max_parent_rss_kib is None or (type(max_parent_rss_kib) is int and max_parent_rss_kib > 0))
    require_no_children()

    def memory():
        rss, high_water = parent_memory()
        require(max_parent_rss_kib is None or max(rss, high_water) <= max_parent_rss_kib)
        return rss, high_water
    target, binary_digest, version = executable(binary)
    approval, pins = inventory(directory, *PUBLIC_SHADOW_LIMITS)
    require(approval == dict(cases=16, sha256=PUBLIC_SHADOW_PIN))
    descriptors = descriptor_count()
    _, peak_parent = memory()
    elapsed, child_rss, wall, floors, parent = [], [], [], [], []
    expected = None
    start = next_start = time.monotonic()
    for _ in range(passes):
        time.sleep(max(0, next_start - time.monotonic()))
        at = time.monotonic()
        next_start = at + interval_seconds
        verify_executable(target, version)
        require(inventory(directory, *PUBLIC_SHADOW_LIMITS) == (approval, pins))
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
        require(inventory(directory, *PUBLIC_SHADOW_LIMITS) == (approval, pins))
        verify_executable(target, version)
        floors.append(launch_control())
        rss, high_water = memory()
        parent.append(rss)
        peak_parent = max(peak_parent, rss, high_water)
        require(descriptor_count() == descriptors)
        require_no_children()
        elapsed.append(round((time.monotonic() - at) * 1000, 3))
    time.sleep(max(0, next_start - time.monotonic()))
    # The last paced interval is part of the observation window. Confirm
    # both pinned inputs again rather than accepting post-pass drift.
    verify_executable(target, version)
    require(inventory(directory, *PUBLIC_SHADOW_LIMITS) == (approval, pins))
    require(descriptor_count() == descriptors)
    require_no_children()
    rss, high_water = memory()
    peak_parent = max(peak_parent, rss, high_water)
    return dict(binary_sha256=binary_digest, corpus_sha256=approval["sha256"],
                passes=passes, cases=len(child_rss), errors=0, descriptors=descriptors,
                descriptor_delta=0, remaining_direct_children=0, pass_ms=stats(elapsed),
                child_peak_rss_kib=stats(child_rss), case_median_ms=stats(wall),
                launch_control_rss_kib=stats(floors), parent_rss_kib=stats(parent),
                parent_peak_rss_kib=peak_parent, max_parent_rss_kib=max_parent_rss_kib,
                elapsed_seconds=round(time.monotonic() - start, 3))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--passes", type=int, default=30, metavar=f"1..{MAX_PASSES}")
    parser.add_argument("--interval-seconds", type=int, default=20, choices=range(1, 61), metavar="1..60")
    parser.add_argument("--max-parent-rss-kib", type=int,
                        help="fail on parent process peak RSS above this value")
    args = parser.parse_args()
    if sys.platform != "linux":
        parser.error("requires Linux")
    if not 1 <= args.passes <= MAX_PASSES:
        parser.error(f"--passes must be between 1 and {MAX_PASSES}")
    if args.max_parent_rss_kib is not None and args.max_parent_rss_kib <= 0:
        parser.error("--max-parent-rss-kib must be positive")
    try:
        report = soak(args.directory, args.binary, args.passes, args.interval_seconds,
                      max_parent_rss_kib=args.max_parent_rss_kib)
    except (KeyError, OSError, RuntimeError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "Public shadow soak failed.\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
