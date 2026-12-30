"""Sample Linux proportional set size while four audited planners overlap."""
from contextlib import ExitStack
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import time

from scale_gate import fixture, dense_fixture, verify, verify_dense, run_plan, OUTPUT_LIMIT


def rollup(text):
    values = {}
    for line in text.splitlines():
        key, _, tail = line.partition(":")
        if key in ("Rss", "Pss"):
            fields = tail.split()
            if key in values or len(fields) != 2 or fields[1] != "kB" or not fields[0].isascii() or not fields[0].isdigit():
                raise ValueError("invalid rollup")
            values[key] = int(fields[0])
    if not 0 < values.get("Pss", 0) <= values.get("Rss", 0):
        raise ValueError("missing or inconsistent rollup")
    return values["Rss"], values["Pss"]


def stop(child):
    if child.poll() is None:
        child.kill()
    child.wait()


def measure(binary, count):
    binary = Path(binary).resolve(strict=True)
    cases = []
    for make, audit in ((fixture, verify), (dense_fixture, verify_dense)):
        data = make(count)
        with tempfile.TemporaryFile() as source:
            source.write(data)
            source.flush()
            _, report = run_plan(str(binary), source, output_limit=OUTPUT_LIMIT)
        audit(report, count)
        cases.append((data, hashlib.sha256(report).digest()))

    with ExitStack() as stack:
        tasks = []
        for data, digest in cases * 2:
            source = stack.enter_context(tempfile.TemporaryFile())
            source.write(data)
            source.seek(0)
            output = stack.enter_context(tempfile.TemporaryFile())
            tasks.append((source, output, digest))
        children = []
        deadline = time.monotonic() + 60
        for source, output, _ in tasks:
            child = subprocess.Popen([binary, "plan"], stdin=source, stdout=output,
                                     stderr=subprocess.DEVNULL, env={})
            stack.callback(stop, child)
            children.append(child)
        samples = peak_pss = peak_rss = 0
        # Do not reap during a sweep. Discard any sweep spanning a child exit.
        while time.monotonic() < deadline and all(c.poll() is None for c in children):
            try:
                rows = []
                for child in children:
                    proc = Path("/proc") / str(child.pid)
                    if not (proc / "exe").samefile(binary):
                        raise ValueError("unexpected process image")
                    rows.append(rollup((proc / "smaps_rollup").read_text()))
            except (OSError, ValueError):
                if any(c.poll() is not None for c in children):
                    break
                raise
            if any(c.poll() is not None for c in children):
                break
            samples += 1
            peak_pss = max(peak_pss, sum(row[1] for row in rows))
            peak_rss = max(peak_rss, sum(row[0] for row in rows))
            time.sleep(0.002)
        for child, (_, output, digest) in zip(children, tasks, strict=True):
            if child.wait(timeout=max(0, deadline - time.monotonic())):
                raise ValueError("planner failed")
            output.seek(0)
            result = output.read(OUTPUT_LIMIT + 1)
            if len(result) > OUTPUT_LIMIT or hashlib.sha256(result).digest() != digest:
                raise ValueError("concurrent report drift")
        if not samples:
            raise ValueError("no complete overlapping sample")
        return dict(updates_per_plan=count, simultaneous_plans=4, complete_sweeps=samples,
                    sampled_peak_sum_pss_kib=peak_pss, sampled_peak_sum_rss_kib=peak_rss)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/renovo")
    args = parser.parse_args()
    try:
        print(json.dumps(measure(args.binary, 4096)))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        parser.exit(2, "Concurrent memory observation unavailable or invalid\n")
