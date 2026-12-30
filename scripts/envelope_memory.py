"""Measure typed request decoding before any network lookup or Git write on Linux."""
import argparse
import json
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile

from compare import require
from manifest_memory import workload


def sample(binary, command, stream, expected):
    stream.seek(0)
    with tempfile.TemporaryFile() as output, tempfile.TemporaryFile() as errors:
        descriptors = output.fileno(), errors.fileno()
        measured = subprocess.run(
            [sys.executable, "-I", "-S", "-B", str(Path(__file__).with_name("benchmark.py")),
             "--rejection-usage", *map(str, descriptors), str(binary), *command],
            env={}, stdin=stream, pass_fds=descriptors, capture_output=True, check=True, timeout=130)
        status, peak, elapsed, control = map(int, measured.stdout.split())
        require(not measured.stderr and peak > 0 and elapsed > 0 and control > 0)
        errors.seek(0)
        require(status == 1 and output.tell() == 0)
        require(errors.read(128) == b"renovo: " + expected + b"\n")
        return peak, elapsed / 1e6, control


def compare(before, after, runs):
    # Prepare the input in a separate process so its memory is not charged to
    # subsequent child processes by the OS at launch.
    with tempfile.TemporaryFile() as stream:
        reports = {}
        for name, (args, expected) in CASES.items():
            stream.seek(0)
            stream.truncate()
            subprocess.run([sys.executable, "-B", __file__, "--generate", name],
                           stdout=stream, check=True)
            sizes = stream.tell()
            require(1048576 < sizes < 16777216)
            observations = [[], []]
            for i in range(1 + runs):
                for j in ((0, 1) if i % 2 else (1, 0)):
                    observations[j].append(sample((before, after)[j], args, stream, expected))
            reports[name] = dict(input_bytes=sizes,
                peak_kib=[max(x[0] for x in seq) for seq in observations],
                launch_control_kib=[max(x[2] for x in seq) for seq in observations],
                median_ms=[round(statistics.median(x[1] for x in seq[1:]), 2)
                           for seq in observations])
        return reports


def rejected_lock(padding=3 << 20):
    # Whitespace changes byte volume without scaling the parsed package graph.
    # The candidate changes an unrelated root field. Never reach Git.
    integrity = "sha512-" + "A" * 86 + "=="

    def url(version):
        return f"https://example.invalid/demo-{version}.tgz"

    def lock(version, extra):
        packages = {"": {"dependencies": {"demo": version}},
                    "node_modules/demo": dict(version=version, integrity=integrity, resolved=url(version))}
        value = dict(lockfileVersion=3, packages=packages, marker=extra)
        return json.dumps(value, separators=(",", ":")) + " " * padding

    files = {"package.json": '{"dependencies":{"demo":"1.0.0"}}',
             "package-lock.json": lock("1.0.0", False)}
    snapshot = dict(files=files, revision="a" * 40, releases={"npm:demo": ["1.2.0"]},
                    config='{"groupName":"all","groupSingleUpdates":true}')
    receipt = dict(manager="npm", package="demo", file="package.json", version="1.2.0",
                   integrity=integrity, resolved=url("1.2.0"))
    return dict(snapshot=snapshot, candidates={"package-lock.json": lock("1.2.0", True)},
                trusted=[receipt])


CASES = {
    "candidate": (["branch-locked", "all", "a" * 40], b"artifact verification failed"),
    "public": (["plan-public"], b"public plan requires empty releases"),
    "locked": (["branch-locked", "all", "a" * 40], b"missing snapshot revision"),
}


def gate(metrics):
    require(metrics.keys() == CASES.keys())
    for report in metrics.values():
        require(1048576 < report["input_bytes"] < 16777216)
        require(len(report["peak_kib"]) == len(report["median_ms"]) == 2)
        controls = report.get("launch_control_kib")
        require(type(controls) is list and len(controls) == 2)
        require(all(type(rss) is int and 0 < rss <= 32768 for rss in controls))
        require(all(type(rss) is int and 0 < rss <= 32768 for rss in report["peak_kib"]))
        require(all(type(ms) in (int, float) and 0 < ms <= 2000 for ms in report["median_ms"]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--generate", choices=CASES)
    parser.add_argument("--before", type=Path)
    parser.add_argument("--after", type=Path)
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--gate", action="store_true")
    args = parser.parse_args()
    if args.generate == "candidate":
        json.dump(rejected_lock(), sys.stdout, separators=(",", ":"))
        return
    if args.generate:
        meta = dict(repository="example/project", permits=[]) if args.generate == "public" else dict(trusted=[])
        json.dump(dict(snapshot=json.loads(workload()), **meta), sys.stdout, separators=(",", ":"))
        return
    if not args.before or not args.after or args.runs < 1 or sys.platform != "linux":
        parser.error("two Linux binaries and a positive repeat count are required")
    metrics = compare(str(args.before.resolve()), str(args.after.resolve()), args.runs)
    print(json.dumps(metrics))
    if args.gate:
        gate(metrics)


if __name__ == "__main__":
    main()
