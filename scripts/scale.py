"""Profile a cross-directory npm group against two local binaries on Linux."""
import argparse
import json
import sys

from benchmark import benchmark


def fixture(count):
    obj = {
        "files": {f"projects/{i}/package.json": '{"dependencies":{"widget":"1.0.0"}}'
                  for i in range(count)},
        "config": "{packageRules:[{matchManagers:['npm'],groupName:'all'}]}",
        "releases": {"npm:widget": ["1.1.0"]},
    }
    return json.dumps(obj, separators=(",", ":")).encode()


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("before")
    p.add_argument("after")
    p.add_argument("--count", type=int, default=4096)
    p.add_argument("--runs", type=int, default=3)
    args = p.parse_args()
    if sys.platform != "linux" or not 1 <= args.count <= 16384 or args.runs < 1:
        p.error("Linux, 1 to 16384 files and at least one repeat required")
    data = fixture(args.count)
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
