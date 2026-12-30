"""Profile a sparse or dense npm group against two local binaries on Linux."""
import argparse
import json
import sys

from benchmark import benchmark, run_plan


def fixture(count, releases=1):
    obj = {
        "files": {f"projects/{i}/package.json": '{"dependencies":{"widget":"1.0.0"}}'
                  for i in range(count)},
        "config": "{packageRules:[{matchManagers:['npm'],groupName:'all'}]}",
        "releases": {"npm:widget": [f"1.{minor}.0" for minor in range(1, releases + 1)]},
    }
    return json.dumps(obj, separators=(",", ":")).encode()


def dense_fixture(count):
    pins = {f"dep-{i}": "1.0.0" for i in range(count)}
    manifest = json.dumps({"dependencies": pins}, separators=(",", ":"))
    return json.dumps({"files": {"package.json": manifest},
                       "config": "{groupName:'all'}",
                       "releases": {"npm:" + name: ["1.1.0"] for name in pins}},
                      separators=(",", ":")).encode()


def verify_dense(data, count):
    from compare import load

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


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("before")
    p.add_argument("after")
    p.add_argument("--count", type=int, default=4096)
    p.add_argument("--dense", action="store_true", help="use one manifest containing --count dependencies")
    p.add_argument("--releases", type=int, default=1, help="shared SemVer release history length")
    p.add_argument("--runs", type=int, default=3)
    args = p.parse_args()
    if sys.platform != "linux" or not 1 <= args.count <= 16384 or args.runs < 1:
        p.error("Linux, 1 to 16384 updates and at least one repeat required")
    if not 1 <= args.releases <= 16384:
        p.error("1 to 16384 releases required")
    if args.dense and args.releases != 1:
        p.error("dense mode requires one release per dependency")
    data = dense_fixture(args.count) if args.dense else fixture(args.count, args.releases)
    try:
        options = {}
        if args.dense:
            import hashlib
            import tempfile

            from workspace_scale import OUTPUT_LIMIT

            options["output_limit"] = OUTPUT_LIMIT
        baseline = benchmark(args.before, data, args.runs, **options)
        changed = benchmark(args.after, data, args.runs, **options)
        if baseline["report_sha256"] != changed["report_sha256"]:
            raise ValueError("different output")
        if args.dense:
            with tempfile.TemporaryFile() as snapshot:
                snapshot.write(data)
                snapshot.flush()
                for binary in (args.before, args.after):
                    _, report = run_plan(binary, snapshot, output_limit=OUTPUT_LIMIT)
                    verify_dense(report, args.count)
                    if hashlib.sha256(report).hexdigest() != baseline["report_sha256"]:
                        raise ValueError("dense report changed after measurement")
        print(json.dumps({"before": baseline, "after": changed}, indent=2))
    except (KeyError, OSError, TypeError, ValueError):
        p.exit(1, "Comparison failed or produced different reports.\n")


if __name__ == "__main__":
    main()
