#!/usr/bin/env python3
"""Measure end-to-end Linux renovo plan invocations without a registry or SCM."""

import os
import select
import signal
import sys
import time


def wait_for_plan(pid, timeout=60, *, capture=None):
    # pidfd becomes readable on exit without polling or losing wait4 usage.
    try:
        deadline = time.monotonic() + timeout
        if capture is not None:
            reader, data, limit = capture
            while True:
                remaining = deadline - time.monotonic()
                if remaining <= 0 or not select.select([reader], [], [], remaining)[0]:
                    raise ValueError("planner deadline exceeded")
                chunk = os.read(reader, min(65536, limit + 1 - len(data)))
                if not chunk:
                    break
                if len(data) + len(chunk) > limit:
                    raise ValueError("planner output exceeds limit")
                data.extend(chunk)
        fd = os.pidfd_open(pid)
        try:
            if not select.select([fd], [], [], max(0, deadline - time.monotonic()))[0]:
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


class DigestCapture:
    """A write-only capture for replaying a previously checked report."""

    def __init__(self):
        import hashlib
        self.size = 0
        self.digest = hashlib.sha256()

    def __len__(self):
        return self.size

    def extend(self, chunk):
        self.digest.update(chunk)
        self.size += len(chunk)


def run_plan(binary, snapshot, command="plan", *, output_limit=None, digest_only=False, profile=False):
    from contextlib import ExitStack
    import tempfile

    with ExitStack() as stack, open(os.devnull, "wb") as sink:
        capture = None
        if output_limit is None:
            if digest_only:
                raise ValueError("streaming requires an output limit")
            output = stack.enter_context(tempfile.TemporaryFile())
        else:
            if type(output_limit) is not int or output_limit <= 0:
                raise ValueError("invalid planner output limit")
            reader, writer = os.pipe()
            stack.callback(os.close, reader)
            output = stack.enter_context(os.fdopen(writer, "wb", buffering=0))
            data = DigestCapture() if digest_only else bytearray()
            capture = reader, data, output_limit
        snapshot.seek(0)
        redirects = [(os.POSIX_SPAWN_DUP2, file.fileno(), fd)
                     for fd, file in enumerate((snapshot, output, sink))]
        start = time.perf_counter_ns()
        pid = os.posix_spawnp(binary, [binary, command], {}, file_actions=redirects)
        if capture is not None:
            output.close()
            _, status, usage = wait_for_plan(pid, capture=capture)
        else:
            _, status, usage = wait_for_plan(pid)
        elapsed = time.perf_counter_ns() - start
        if status:
            raise ValueError("planner failed")
        if capture is None:
            output.seek(0)
            data = output.read()
        metrics = {
            "wall_ns": elapsed,
            "child_max_rss_kib": usage.ru_maxrss,
            "child_cpu_seconds": usage.ru_utime + usage.ru_stime,
        }
        if profile:
            metrics.update(start_ns=start, end_ns=start + elapsed, report_bytes=len(data),
                           child_user_seconds=usage.ru_utime, child_system_seconds=usage.ru_stime,
                           child_input_blocks=usage.ru_inblock, child_output_blocks=usage.ru_oublock)
        return metrics, data.digest.hexdigest() if digest_only else data


def invoke(binary, snapshot, command="plan", *, output_limit=None):
    import hashlib
    import json

    metrics, data = run_plan(binary, snapshot, command, output_limit=output_limit)
    report = json.loads(data)
    if not isinstance(report, dict) or type(report.get("schema")) is not int or report["schema"] != 1:
        raise ValueError("unexpected report")
    return metrics, hashlib.sha256(data).hexdigest()


def benchmark(binary, data, count, *, command="plan", output_limit=None):
    import hashlib
    import statistics
    import tempfile

    options = {} if output_limit is None else {"output_limit": output_limit}
    with tempfile.TemporaryFile() as snapshot:
        snapshot.write(data)
        snapshot.flush()
        first, digest = invoke(binary, snapshot, command, **options)
        repeated = []
        for _ in range(count):
            if output_limit is None:
                sample, current = invoke(binary, snapshot, command)
            else:
                # The first run validated schema and JSON. Every subsequent
                # byte must match it, including trailing whitespace.
                sample, current = run_plan(binary, snapshot, command, digest_only=True, **options)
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


def four_usage(binary, command, limit, descriptors):
    """Spawn four audited plans without the fixture generator's resident heap."""
    from concurrent.futures import ThreadPoolExecutor
    from threading import Barrier

    if (len(descriptors) != 4 or len(set(descriptors)) != 4 or min(descriptors) < 3
            or limit <= 0 or not os.path.isabs(binary)):
        raise ValueError("invalid measurement inputs")
    # pass_fds makes the input files inheritable in this launcher. Each
    # child gets only its own snapshot on stdin, never a sibling descriptor.
    for fd in descriptors:
        os.set_inheritable(fd, False)
    barrier = Barrier(4, timeout=10)

    def worker(fd):
        with os.fdopen(fd, "rb") as stream:
            barrier.wait()
            metrics, digest = run_plan(binary, stream, command, output_limit=limit, digest_only=True)
        return metrics["child_max_rss_kib"], metrics["wall_ns"], digest

    with ThreadPoolExecutor(max_workers=4) as pool:
        rows = list(pool.map(worker, descriptors))
    for rss, elapsed, digest in rows:
        print(rss, elapsed, digest)


def profile_usage(binary, command, limit, descriptors):
    """Rich wait4 accounting from a fresh launcher, one or four planners."""
    import json
    from concurrent.futures import ThreadPoolExecutor
    from threading import Barrier

    if (len(descriptors) not in (1, 4) or len(set(descriptors)) != len(descriptors)
            or min(descriptors) < 3 or limit <= 0 or not os.path.isabs(binary)):
        raise ValueError("invalid profile inputs")
    for fd in descriptors:
        os.set_inheritable(fd, False)
    probe = os.posix_spawn("/bin/true", ["/bin/true"], {})
    _, status, usage = wait_for_plan(probe)
    if status:
        raise ValueError("launch control failed")
    barrier = Barrier(len(descriptors), timeout=10)

    def worker(fd):
        with os.fdopen(fd, "rb") as stream:
            barrier.wait()
            metrics, digest = run_plan(binary, stream, command, output_limit=limit,
                                       digest_only=True, profile=True)
        return dict(metrics, report_sha256=digest)

    if len(descriptors) == 1:
        rows = [worker(descriptors[0])]
    else:
        with ThreadPoolExecutor(max_workers=len(descriptors)) as pool:
            rows = list(pool.map(worker, descriptors))
    span = max(row["end_ns"] for row in rows) - min(row["start_ns"] for row in rows)
    print(json.dumps(dict(rows=rows, batch_wall_ns=span,
                          noop_child_peak_rss_kib=usage.ru_maxrss), sort_keys=True))


def rejection_usage(output, errors, binary, *args):
    # This entry point runs under -I -S. Keep imports above limited to the
    # wait loop. Linux wait4 includes the launch footprint before exec.
    if min(output, errors) < 3 or output == errors or not os.path.isabs(binary):
        raise ValueError("invalid measurement descriptors or binary")
    actions = [(os.POSIX_SPAWN_DUP2, output, 1), (os.POSIX_SPAWN_DUP2, errors, 2),
               (os.POSIX_SPAWN_CLOSE, output), (os.POSIX_SPAWN_CLOSE, errors)]
    start = time.perf_counter_ns()
    pid = os.posix_spawn(binary, [binary, *args], {}, file_actions=actions)
    _, status, stats = wait_for_plan(pid)
    elapsed = time.perf_counter_ns() - start
    # A separate no-op child records the approximate minimum measurable
    # peak. Never subtract it from the planner value or the release gate.
    pid = os.posix_spawn("/bin/true", ["true"], {}, file_actions=actions)
    _, probe_status, probe = wait_for_plan(pid)
    if probe_status:
        raise ValueError("launch control failed")
    print(os.waitstatus_to_exitcode(status), stats.ru_maxrss, elapsed, probe.ru_maxrss)


def main():
    if sys.argv[1:2] == ["--four-usage"]:
        four_usage(sys.argv[2], sys.argv[3], int(sys.argv[4]), list(map(int, sys.argv[5:])))
        return
    if sys.argv[1:2] == ["--profile-usage"]:
        profile_usage(sys.argv[2], sys.argv[3], int(sys.argv[4]), list(map(int, sys.argv[5:])))
        return
    if sys.argv[1:2] == ["--rejection-usage"]:
        rejection_usage(int(sys.argv[2]), int(sys.argv[3]), *sys.argv[4:])
        return
    import argparse
    import json
    from pathlib import Path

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
