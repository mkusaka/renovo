#!/usr/bin/env python3
"""Measure startup and repeated in-process grouping for two verified Linux workers."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import select
import statistics
import subprocess
import sys
import time

from compare import REVISION, load, normalize, require
from groups_oracle import FIXTURE, PROBE, verify


def node_worker(snapshot):
    imports, marker, body = PROBE.partition("const snapshot = JSON.parse(readFileSync(0, 'utf8'));")
    require(marker and body)
    # Both workers embed the same fixture and start work after one byte on stdin.
    return imports + """
const text = """ + json.dumps(snapshot.decode()) + """;
console.log("ready");
for await (const command of process.stdin) {
    if (command.toString() !== '+') throw Error('invalid request');
    const snapshot = JSON.parse(text);
""" + body + "\n}\n"


def memory(pid):
    fields = {}
    for line in Path(f"/proc/{pid}/status").read_text().splitlines():
        if line.startswith(("VmRSS:", "VmHWM:")):
            name, value, unit = line.split()
            require(unit == "kB")
            fields[name] = int(value)
    return {"rss_kib": fields["VmRSS:"], "peak_rss_kib": fields["VmHWM:"]}


def receive(worker, start, *, timeout=300):
    # A readable pipe may contain just one byte. Apply a single deadline
    # across all fragments and never wait on a buffered readline.
    deadline = start + int(timeout * 1_000_000_000)
    line = bytearray()
    while True:
        remaining = deadline - time.perf_counter_ns()
        require(remaining > 0 and select.select([worker.stdout], [], [], remaining / 1e9)[0])
        chunk = os.read(worker.stdout.fileno(), 65536 - len(line))
        require(chunk)
        line.extend(chunk)
        if b"\n" in chunk:
            require(chunk.index(b"\n") == len(chunk) - 1)
            break
        require(len(line) < 65536)
    elapsed = time.perf_counter_ns() - start
    require(elapsed <= deadline - start)
    return bytes(line).strip(), {"wall_ns": elapsed, **memory(worker.pid)}


def measure(command, cwd, count, expected, *, dense_input=None):
    env = {"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"}
    if dense_input is not None:
        env["RENOVO_BENCH_DENSE"] = dense_input.decode()
    start = time.perf_counter_ns()
    with subprocess.Popen(command, cwd=cwd, env=env, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as worker:
        try:
            line, startup = receive(worker, start)
            require(line == b"ready")
            samples = []
            for _ in range(count + 1):
                start = time.perf_counter_ns()
                worker.stdin.write(b"+")
                worker.stdin.flush()
                line, sample = receive(worker, start)
                result = load(line)
                require(normalize({**result, "schema": 1}, reference=True) == expected)
                samples.append(sample)
            worker.stdin.close()
            require(worker.wait(timeout=30) == 0)
        finally:
            if worker.poll() is None:
                worker.kill()
    first, repeated = samples[0], samples[1:]
    return {"startup": startup, "first": first, "repeated": repeated,
            "median_repeated_wall_ns": statistics.median(row["wall_ns"] for row in repeated)}


def expanded(snapshot, reference):
    """Expand both sides independently of the planner under test."""
    case = load(snapshot)
    versions = {"blocked": "1.0.0"}
    for group in reference["groups"]:
        prefix = {"all packages": "alpha", "b packages": "beta"}[group["name"]]
        sample = group["updates"][0]
        updates = []
        for i in range(128):
            name = f"{prefix}-{i:03}"
            versions[name] = "1.0.0"
            updates.append(dict(sample, dep=dict(sample["dep"], name=name)))
        group["updates"] = updates
    case["files"]["package.json"] = json.dumps({"dependencies": versions}, separators=(",", ":"))
    case["releases"] = {"npm:" + name: ["1.1.0"] for name in versions}
    data = json.dumps(case, separators=(",", ":")).encode()
    reference["snapshot_sha256"] = hashlib.sha256(data).hexdigest()
    return data, reference


def benchmark(root, binary, runs, *, dense=False):
    snapshot = FIXTURE.read_bytes()
    digest = hashlib.sha256(snapshot).hexdigest()
    reference = load((FIXTURE.parent / "groups.reference.json").read_bytes())
    require(reference["revision"] == REVISION and reference["snapshot_sha256"] == digest)
    if dense:
        snapshot, reference = expanded(snapshot, reference)
        digest = reference["snapshot_sha256"]
    expected = normalize(reference, reference=True)
    verify(root)
    node = ["node", "--permission", "--allow-fs-read=.", "--input-type=module",
            "-e", node_worker(snapshot)]
    return {"revision": REVISION, "snapshot_sha256": digest, "runs": runs,
            "renovo": measure([str(binary.resolve())], None, runs, expected, dense_input=snapshot if dense else None),
            "renovate": measure(node, root, runs, expected)}


def compact(report, limit_kib, max_percent=None):
    """Compare only parity-checked workers. The budget applies to Renovo."""
    result = {"requests_per_worker": report["runs"] + 1}
    for name in ("renovo", "renovate"):
        worker = report[name]
        samples = [worker["startup"], worker["first"], *worker["repeated"]]
        require(len(samples) == report["runs"] + 2)
        peak = max(row["peak_rss_kib"] for row in samples)
        result[name] = {
            "peak_rss_kib": peak,
            "last_rss_kib": samples[-1]["rss_kib"],
            "rss_delta_since_first_kib": samples[-1]["rss_kib"] - samples[1]["rss_kib"],
            "first_ms": round(worker["first"]["wall_ns"] / 1e6, 3),
            "startup_ms": round(worker["startup"]["wall_ns"] / 1e6, 3),
            "median_ms": round(worker["median_repeated_wall_ns"] / 1e6, 3),
        }
    current = result["renovo"]["peak_rss_kib"]
    baseline = result["renovate"]["peak_rss_kib"]
    require(current > 0 and baseline > 0)
    require(max_percent is None or max_percent > 0)
    result["peak_percent_of_upstream"] = round(100 * current / baseline, 3)
    result["max_percent_of_upstream"] = max_percent
    result["within_budget"] = current <= limit_kib and (
        max_percent is None or 100 * current <= max_percent * baseline
    )
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="Prepared upstream tree, see docs/oracle.md")
    parser.add_argument("--binary", type=Path, default=Path("target/release/examples/group_benchmark"))
    parser.add_argument("--dense", action="store_true", help="Use 257 synthetic npm declarations")
    parser.add_argument("--runs", type=int, default=20)
    parser.add_argument("--check-rss-kib", type=int,
                        help="Print paired summary and enforce a Renovo worker peak RSS ceiling")
    parser.add_argument("--max-upstream-percent", type=int,
                        help="Also cap peak RSS as a percentage of the paired Renovate worker")
    args = parser.parse_args()
    if args.max_upstream_percent is not None and (
            args.max_upstream_percent <= 0 or args.check_rss_kib is None):
        parser.error("Relative memory checks require a positive percentage and --check-rss-kib")
    if args.check_rss_kib is not None and args.check_rss_kib <= 0:
        parser.error("Expected a positive KiB limit")
    if sys.platform != "linux" or not 1 <= args.runs <= 10000:
        parser.error("Linux and 1 to 10000 repetitions required")
    try:
        report = benchmark(args.root, args.binary, args.runs, dense=args.dense)
        if args.check_rss_kib is not None:
            result = compact(report, args.check_rss_kib, args.max_upstream_percent)
            print(json.dumps(result))
            if not result["within_budget"]:
                parser.exit(1, "Grouping worker exceeded its memory budget\n")
        else:
            print(json.dumps(report, indent=2))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as exc:
        parser.exit(1, f"Grouping benchmark failed ({type(exc).__name__})\n")


if __name__ == "__main__":
    main()
