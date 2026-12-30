"""Exercise dense, sparse and shared-lock plans and both Git object formats."""
import argparse
from contextlib import ExitStack
import hashlib
import json
import subprocess
import tempfile
import sys
from pathlib import Path

from benchmark import benchmark, run_plan
from compare import load
from scale import fixture
from git_scale import trial
from workspace_scale import OUTPUT_LIMIT, measure as measure_workspaces


def verify(data, count):
    report = load(data)
    if report["schema"] != 1 or report["warnings"] or report["dependencies"] != count:
        raise ValueError("unexpected scan")
    group, = report["groups"]
    expected = {f"projects/{i}" for i in range(count)}
    if (group["name"] != "all" or len(group["jobs"]) != count
            or group["checked_files"] != sorted(name + "/package.json" for name in expected)):
        raise ValueError("unexpected plan")
    for job in group["jobs"]:
        update, = job["updates"]
        wanted = dict(manager="npm", datasource="npm", file=job["workspace"] + "/package.json",
                      name="widget", current="1.0.0")
        if job["manager"] != "npm" or update["next"] != "1.1.0" or update["dep"] != wanted:
            raise ValueError("incorrect partition")
        expected.remove(job["workspace"])
    if expected:
        raise ValueError("incomplete plan")


def dense_fixture(count):
    pins = {f"dep-{i}": "1.0.0" for i in range(count)}
    manifest = json.dumps({"dependencies": pins}, separators=(",", ":"))
    return json.dumps({"files": {"package.json": manifest},
                       "config": "{groupName:'all'}",
                       "releases": {"npm:" + name: ["1.1.0"] for name in pins}},
                      separators=(",", ":")).encode()


def verify_dense(data, count):
    report = load(data)
    group, = report["groups"]
    job, = group["jobs"]
    if (report["schema"] != 1 or report["warnings"] or report["dependencies"] != count
            or group["name"] != "all" or group["checked_files"] != ["package.json"]
            or job["manager"] != "npm" or job["workspace"] != "." or len(job["updates"]) != count):
        raise ValueError("unexpected dense plan")
    expected = {f"dep-{i}" for i in range(count)}
    for update in job["updates"]:
        dep = update["dep"]
        if (dep["file"] != "package.json" or dep["manager"] != "npm"
                or dep["datasource"] != "npm" or dep["current"] != "1.0.0"
                or update["next"] != "1.1.0"):
            raise ValueError("incorrect dense update")
        expected.remove(dep["name"])
    if expected:
        raise ValueError("incomplete dense plan")


def dense_patch(binary, count):
    snapshot = dense_fixture(count)
    proc = subprocess.run([binary, "patch", "all"], input=snapshot, env={},
                          capture_output=True, timeout=60, check=True)
    expected = {"dependencies": {f"dep-{i}": "1.1.0" for i in range(count)}}
    files = {"package.json": json.dumps(expected, separators=(",", ":"))}
    if proc.stderr or json.loads(proc.stdout) != files:
        raise ValueError("incorrect dense patch")
    updated = json.loads(snapshot)
    updated["files"] = files
    replay = subprocess.run([binary, "plan"], input=json.dumps(updated).encode(), env={},
                            capture_output=True, timeout=60, check=True)
    result = json.loads(replay.stdout)
    if (replay.stderr or result["schema"] != 1 or result["dependencies"] != count
            or result["warnings"] or result["groups"]):
        raise ValueError("dense patch was not idempotent")
    print(json.dumps({"patched": count, "pending": 0,
                      "sha256": hashlib.sha256(files["package.json"].encode()).hexdigest()}))


class MemoryBudgetExceeded(ValueError):
    """Valid child accounting exceeded an operator limit."""


def concurrent_plans(binary, cases, max_rss_kib, *, command="plan", max_total_kib=None,
                     output_limit=OUTPUT_LIMIT):
    """Measure two copies of each workload from a fresh Linux launcher."""
    if len(cases) != 2 or max_rss_kib <= 0:
        raise ValueError("invalid concurrent plan budget")
    with ExitStack() as stack:
        descriptors = []
        for snapshot, _ in cases * 2:
            source = stack.enter_context(tempfile.TemporaryFile())
            source.write(snapshot)
            source.flush()
            descriptors.append(source.fileno())
        child = subprocess.run(
            [sys.executable, "-I", "-S", "-B", str(Path(__file__).with_name("benchmark.py")),
             "--four-usage", str(Path(binary).resolve(strict=True)), command, str(output_limit),
             *map(str, descriptors)], pass_fds=descriptors, env={}, stdin=subprocess.DEVNULL,
            capture_output=True, check=True, timeout=90)
    if child.stderr:
        raise ValueError("unexpected measurement diagnostics")
    rows = []
    for line, (_, expected) in zip(child.stdout.decode("ascii").splitlines(), cases * 2, strict=True):
        rss, ns, digest = line.split()
        if digest != expected:
            raise ValueError("concurrent report drift")
        if int(ns) <= 0:
            raise ValueError("invalid concurrent duration")
        rows.append((int(rss), int(ns)))
    peaks = [rss for rss, _ in rows]
    if min(peaks) <= 0:
        raise ValueError("invalid concurrent RSS")
    if max(peaks) > max_rss_kib:
        raise MemoryBudgetExceeded("concurrent child exceeded memory budget")
    if max_total_kib is not None and sum(peaks) > max_total_kib:
        raise MemoryBudgetExceeded("combined peak memory budget exceeded")
    return dict(concurrent_plans=len(rows), child_peaks_kib=peaks,
                sum_child_peaks_kib=sum(peaks),
                slowest_ms=round(max(ns for _, ns in rows) / 1_000_000, 3))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/renovo")
    parser.add_argument("--max-rss-kib", type=int, default=65536)
    parser.add_argument("--max-median-ms", type=int, default=5000)
    parser.add_argument("--max-total-kib", type=int, default=196608,
                        help="ceiling on the sum of four individual peak RSS measurements")
    args = parser.parse_args()
    if min(args.max_total_kib, args.max_rss_kib, args.max_median_ms) <= 0:
        parser.error("budgets must be positive")
    if sys.platform != "linux":
        parser.error("requires Linux")
    count = 4096
    failed = False
    cases = []
    try:
        for jobs, make, check in ((count, fixture, verify), (1, dense_fixture, verify_dense)):
            snapshot = make(count)
            result = benchmark(args.binary, snapshot, 3, output_limit=OUTPUT_LIMIT)
            with tempfile.TemporaryFile() as source:
                source.write(snapshot)
                source.flush()
                audit, data = run_plan(args.binary, source, output_limit=OUTPUT_LIMIT)
            check(data, count)
            if hashlib.sha256(data).hexdigest() != result["report_sha256"]:
                raise ValueError("unstable output")
            rss = max(result["first"]["child_max_rss_kib"], result["repeated_peak_child_rss_kib"],
                      audit["child_max_rss_kib"])
            wall = result["repeated_median_wall_ns"] / 1_000_000
            print(json.dumps({"jobs": jobs, "updates": count, "peak_rss_kib": rss,
                              "median_ms": round(wall, 3)}), flush=True)
            failed |= rss > args.max_rss_kib or wall > args.max_median_ms
            cases.append((snapshot, result["report_sha256"]))
        concurrent = concurrent_plans(args.binary, cases, args.max_rss_kib,
                                      max_total_kib=args.max_total_kib)
        print(json.dumps(concurrent), flush=True)
        shared = measure_workspaces(args.binary)
        print(json.dumps(shared), flush=True)
        failed |= shared["peak_rss_kib"] > args.max_rss_kib or shared["median_ms"] > args.max_median_ms
        dense_patch(args.binary, count)
        binaries = {"candidate": Path(args.binary).resolve(strict=True)}
        for algorithm in ("sha1", "sha256"):
            results = trial(binaries, algorithm, 256, 3)
            print(json.dumps({"git": algorithm, "files": 256, "results": results}), flush=True)
            failed |= any(row["median_ms"]["candidate"] > args.max_median_ms
                          for row in results.values())
        return int(failed)
    except MemoryBudgetExceeded as error:
        parser.exit(1, f"{error}\n")
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        parser.exit(2, "Scale check failed\n")


if __name__ == "__main__":
    sys.exit(main())
