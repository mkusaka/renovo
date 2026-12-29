"""Profile a cross-directory npm group against two local binaries on Linux."""
import argparse
import json
import sys

from benchmark import benchmark


def fixture(count, releases=1):
    obj = {
        "files": {f"projects/{i}/package.json": '{"dependencies":{"widget":"1.0.0"}}'
                  for i in range(count)},
        "config": "{packageRules:[{matchManagers:['npm'],groupName:'all'}]}",
        "releases": {"npm:widget": [f"1.{minor}.0" for minor in range(1, releases + 1)]},
    }
    return json.dumps(obj, separators=(",", ":")).encode()


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("before")
    p.add_argument("after")
    p.add_argument("--count", type=int, default=4096)
    p.add_argument("--releases", type=int, default=1, help="shared SemVer release history length")
    p.add_argument("--runs", type=int, default=3)
    args = p.parse_args()
    if sys.platform != "linux" or not 1 <= args.count <= 16384 or args.runs < 1:
        p.error("Linux, 1 to 16384 files and at least one repeat required")
    if not 1 <= args.releases <= 16384:
        p.error("1 to 16384 releases required")
    data = fixture(args.count, args.releases)
    try:
        baseline = benchmark(args.before, data, args.runs)
        changed = benchmark(args.after, data, args.runs)
        if baseline["report_sha256"] != changed["report_sha256"]:
            raise ValueError("different output")
        print(json.dumps({"before": baseline, "after": changed}, indent=2))
    except (OSError, ValueError):
        p.exit(1, "Comparison failed or produced different reports.\n")


if __name__ == "__main__":
    main()
