"""Check one synthetic npm group across 4,096 independent directories."""
import argparse
import hashlib
import json
import subprocess
import sys

from benchmark import benchmark
from scale import fixture


def verify(data, count):
    report = json.loads(data)
    if report["schema"] != 1 or report["warnings"] or report["dependencies"] != count:
        raise ValueError("unexpected scan")
    group, = report["groups"]
    expected = {f"projects/{i}" for i in range(count)}
    if group["name"] != "all" or len(group["jobs"]) != count:
        raise ValueError("unexpected plan")
    for job in group["jobs"]:
        update, = job["updates"]
        if (job["manager"] != "npm" or update["next"] != "1.1.0"
                or update["dep"]["file"] != job["workspace"] + "/package.json"):
            raise ValueError("incorrect partition")
        expected.remove(job["workspace"])
    if expected:
        raise ValueError("incomplete plan")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/renovo")
    parser.add_argument("--max-rss-kib", type=int, default=65536)
    parser.add_argument("--max-median-ms", type=int, default=5000)
    args = parser.parse_args()
    if sys.platform != "linux":
        parser.error("requires Linux")
    count = 4096
    snapshot = fixture(count)
    try:
        result = benchmark(args.binary, snapshot, 3)
        data = subprocess.run([args.binary, "plan"], input=snapshot, env={},
                              capture_output=True, timeout=60, check=True).stdout
        verify(data, count)
        if hashlib.sha256(data).hexdigest() != result["report_sha256"]:
            raise ValueError("unstable output")
        rss = max(result["first"]["child_max_rss_kib"], result["repeated_peak_child_rss_kib"])
        wall = result["repeated_median_wall_ns"] / 1_000_000
        print(json.dumps({"jobs": count, "peak_rss_kib": rss, "median_ms": round(wall, 3)}))
        return int(rss > args.max_rss_kib or wall > args.max_median_ms)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        parser.exit(2, "Scale check failed\n")


if __name__ == "__main__":
    sys.exit(main())
