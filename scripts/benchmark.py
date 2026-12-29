#!/usr/bin/env python3
"""Measure end-to-end Linux renovo plan invocations without a registry or SCM."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import select
import signal
import statistics
import sys
import tempfile
import time


def wait_for_plan(pid, timeout=60):
    # pidfd becomes readable on exit without polling or losing wait4 usage.
    try:
        fd = os.pidfd_open(pid)
        try:
            if not select.select([fd], [], [], timeout)[0]:
                raise ValueError("planner deadline exceeded")
        finally:
            os.close(fd)
        return os.wait4(pid, 0)
    except BaseException:
        try:
            os.kill(pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        try:
            os.waitpid(pid, 0)
        except ChildProcessError:
            pass
        raise


def invoke(binary, snapshot, command="plan"):
    with tempfile.TemporaryFile() as output, open(os.devnull, "wb") as sink:
        snapshot.seek(0)
        redirects = [(os.POSIX_SPAWN_DUP2, file.fileno(), fd)
                     for fd, file in enumerate((snapshot, output, sink))]
        start = time.perf_counter_ns()
        pid = os.posix_spawnp(binary, [binary, command], {}, file_actions=redirects)
        _, status, usage = wait_for_plan(pid)
        elapsed = time.perf_counter_ns() - start
        if status:
            raise ValueError("planner failed")
        output.seek(0)
        data = output.read()
        report = json.loads(data)
        if not isinstance(report, dict) or report.get("schema") != 1:
            raise ValueError("unexpected report")
        return {
            "wall_ns": elapsed,
            "child_max_rss_kib": usage.ru_maxrss,
            "child_cpu_seconds": usage.ru_utime + usage.ru_stime,
        }, hashlib.sha256(data).hexdigest()


def benchmark(binary, data, count, *, command="plan"):
    with tempfile.TemporaryFile() as snapshot:
        snapshot.write(data)
        snapshot.flush()
        first, digest = invoke(binary, snapshot, command)
        repeated = []
        for _ in range(count):
            sample, current = invoke(binary, snapshot, command)
            if current != digest:
                raise ValueError("plan output changed across invocations")
            repeated.append(sample)
    return {
        "snapshot_sha256": hashlib.sha256(data).hexdigest(),
        "report_sha256": digest,
        "first": first,
        "repeated": repeated,
        "repeated_median_wall_ns": statistics.median(s["wall_ns"] for s in repeated),
        "repeated_peak_child_rss_kib": max(s["child_max_rss_kib"] for s in repeated),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("snapshot", type=Path, nargs="?", default=Path("fixtures/mixed.json"))
    parser.add_argument("--binary", default="target/release/renovo")
    parser.add_argument("--runs", type=int, default=10)
    args = parser.parse_args()
    if sys.platform != "linux" or args.runs < 1:
        parser.error("Linux and at least one repeated run are required")
    try:
        result = benchmark(args.binary, args.snapshot.read_bytes(), args.runs)
    except (OSError, ValueError):
        parser.exit(1, "Benchmark failed: check binary, input and plan determinism.\n")
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
