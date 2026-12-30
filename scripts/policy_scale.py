"""Exercise the full supported 4096-rule inspection budget on Linux."""
import argparse
import hashlib
import json
import subprocess
import sys

from benchmark import benchmark
from compare import load, normalize, require
from rule_index_benchmark import fixture as rule_fixture

COMMAND = "inspect-best-practices-groups"


def fixture():
    rules = [dict(matchPackageNames=[f"mod-{i}"], matchManagers=["npm"], groupName="limited",
                  minimumReleaseAge="7 days", automerge=False) for i in range(4096)]
    return json.dumps({"extends": ["config:best-practices"], "packageRules": rules}).encode()


def inspect(binary):
    data = fixture()
    result = benchmark(binary, data, 3, command=COMMAND)
    proc = subprocess.run([binary, COMMAND], input=data, env={}, capture_output=True,
                          timeout=60, check=True)
    require(not proc.stderr and hashlib.sha256(proc.stdout).hexdigest() == result["report_sha256"])
    report = load(proc.stdout)
    require(report["full_config_supported"] is False and len(report["decisions"]) == 20)
    require(all(row["grouped"] is False and row["automerge"] is False
                and row["platform_automerge"] is True for row in report["decisions"]))
    peak = max(result["first"]["child_max_rss_kib"], result["repeated_peak_child_rss_kib"])
    median = result["repeated_median_wall_ns"] / 1_000_000
    print(json.dumps(dict(rules=4096, peak_rss_kib=peak, median_ms=round(median, 3),
                          snapshot_sha256=result["snapshot_sha256"])))
    return int(peak > 65536 or median > 2000)


def verify_groups(data, count):
    report = load(data)
    normalize(report, reference=False, require_checked_files=True)
    require(type(report["dependencies"]) is int and report["dependencies"] == count and not report["warnings"])
    require(len(report["groups"]) == 2)
    pending = {label: {f"dep-{i}" for i in range(start, count, 2)}
               for start, label in enumerate(("even", "odd"))}
    for group in report["groups"]:
        names = pending.pop(group["name"])
        job, = group["jobs"]
        require(job["workspace"] == "." and job["manager"] == "npm")
        for update in job["updates"]:
            name = update["dep"]["name"]
            require(update["dep"] == dict(name=name, manager="npm", datasource="npm",
                                          file="package.json", current="1.0.0"))
            require(name in names and update["next"] == "1.1.0")
            names.remove(name)
        require(not names)
    require(not pending)


def grouped(binary):
    count = 4096
    snapshot = json.loads(rule_fixture(count, count))
    snapshot["releases"] = {key: ["1.1.0"] for key in snapshot["releases"]}
    data = json.dumps(snapshot).encode()
    result = benchmark(binary, data, 3)
    proc = subprocess.run([binary, "plan"], input=data, env={}, capture_output=True,
                          timeout=60, check=True)
    require(not proc.stderr and hashlib.sha256(proc.stdout).hexdigest() == result["report_sha256"])
    verify_groups(proc.stdout, count)
    peak = max(result["first"]["child_max_rss_kib"], result["repeated_peak_child_rss_kib"])
    median = result["repeated_median_wall_ns"] / 1_000_000
    print(json.dumps(dict(rules=count, updates=count, groups=2, peak_rss_kib=peak,
                          median_ms=round(median, 3), snapshot_sha256=result["snapshot_sha256"])))
    return int(peak > 65536 or median > 2000)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/renovo")
    args = parser.parse_args()
    if sys.platform != "linux":
        parser.error("requires Linux")
    try:
        sys.exit(inspect(args.binary) | grouped(args.binary))
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError):
        parser.exit(1, "Policy scale comparison failed\n")
