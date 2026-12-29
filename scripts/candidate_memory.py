"""Compare held and emitted long-name dependency groups in two Linux CLI builds."""
import argparse
import hashlib
import json
import statistics
import subprocess
import tempfile

from benchmark import invoke
from compare import load, require


def snapshot(count, minimum):
    names = [f"dep-{'x' * 112}-{number}" for number in range(count)]
    return json.dumps({
        "files": {"package.json": json.dumps({"dependencies": dict.fromkeys(names, "1.0.0")})},
        "releases": {"npm:" + name: ["1.1.0"] for name in names},
        "config": json.dumps({"packageRules": [{
            "matchManagers": ["npm"], "groupName": "weekly", "minimumGroupSize": minimum,
        }]}),
    }).encode()


def compare(before, after, count, minimum, repeats):
    data = snapshot(count, minimum)
    samples = [[], []]
    binaries = (before, after)
    digest = None
    with tempfile.TemporaryFile() as file:
        file.write(data)
        file.flush()
        for turn in range(repeats):
            for side in ((0, 1) if turn % 2 == 0 else (1, 0)):
                metrics, actual = invoke(binaries[side], file)
                if digest is None:
                    digest = actual
                require(actual == digest)
                samples[side].append(metrics)
    # Parse the large report after sampling so its decoded object graph
    # cannot raise the inherited high-water mark of later children.
    expected = subprocess.run([before, "plan"], input=data, capture_output=True,
                              env={}, timeout=60, check=True)
    require(not expected.stderr)
    report = load(expected.stdout)
    require(report["schema"] == 1 and report["dependencies"] == count and not report["warnings"])
    if minimum > count:
        require(report["groups"] == [])
    else:
        group, = report["groups"]
        job, = group["jobs"]
        require(group["name"] == "weekly" and len(job["updates"]) == count)
    require(hashlib.sha256(expected.stdout).hexdigest() == digest)
    return dict(dependencies=count, minimum=minimum, report_sha256=digest, runs=repeats,
                peak_kib=[max(m["child_max_rss_kib"] for m in rows) for rows in samples],
                median_cpu_ms=[round(1000 * statistics.median(m["child_cpu_seconds"] for m in rows), 3)
                               for rows in samples])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before")
    parser.add_argument("after")
    parser.add_argument("--count", type=int, default=4096)
    parser.add_argument("--runs", type=int, default=10)
    args = parser.parse_args()
    if not 1 <= args.count <= 4096 or not 1 <= args.runs <= 100:
        parser.error("expected 1–4096 dependencies and 1–100 runs")
    for minimum in (args.count + 1, args.count):
        print(json.dumps(compare(args.before, args.after, args.count, minimum, args.runs)))
