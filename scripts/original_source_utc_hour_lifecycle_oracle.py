"""Replay existing pinned source UTC-hour creation timestamps in ordinary ledgers.

Use only the fixed original raw config/current source group receipts and prior
positive source-event arrays. Scope is deliberately a synthetic single-group
ledger with zero concurrent usage, isolating the already observed hourly rule.
No source runtime, provider or external operation.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import subprocess
from best_practices_oracle import ESLINT, PI, equal
from compare import load, require
from pr_limits_oracle import HOUR_START, NOW, OBSERVATIONS

ROOT = Path(__file__).resolve().parents[1]
FIXTURE_SHA = "4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9"
# These are the previously independently pinned-source positive counts for
# OBSERVATIONS, including exclusion at the exact boundary and duplicates.
SOURCE_COUNTS = (0, 1, 2, 1, 3)


def expectation():
    raw = (ROOT/"tests/support/original_complete_tree_cases.json").read_bytes()
    equal(hashlib.sha256(raw).hexdigest(), FIXTURE_SHA)
    frozen = load(raw)
    result = {}
    for project in (ESLINT, PI):
        source = frozen["projects"][project]
        receipt = source["expected_pin_receipt"]
        config = source["profile"]["config"]
        equal(hashlib.sha256(config.encode()).hexdigest(), receipt["config_sha256"])
        group = dict(name=receipt["source_branch"], updates=[
            dict(dep=dict(file="package.json", manager="npm", datasource="npm", name=name, current=current),
                 next=target)
            for name, current, target in receipt["selected"]
        ])
        base = receipt["local_base"]
        snapshot = dict(base=base, complete=True, desired=[group], open=[],
                        policy=dict(dependencyDashboard=True, automerge=False, prConcurrentLimit=0, prHourlyLimit=0),
                        repository_lifecycle_policy=dict(base=base, config=config, config_sha256=receipt["config_sha256"]))
        rows = []
        for (_, times), count in zip(OBSERVATIONS, SOURCE_COUNTS, strict=True):
            # No source runtime invocation: existing source expected counts are
            # checked against the independent calendar boundary and raw list.
            equal(sum(HOUR_START < t <= NOW for t in times), count)
            expected = "hold_quota" if project == PI and count >= 2 else "create"
            rows.append(dict(observation=dict(now=NOW, created_prs=list(times)),
                             usage=dict(now=NOW, hour_start=HOUR_START, created_this_hour=count),
                             expected_action=expected))
        result[project] = dict(snapshot=snapshot, rows=rows)
    return result


def evaluate(binary, snapshot):
    proc = subprocess.run([str(binary), "lifecycle"], input=json.dumps(snapshot).encode(), env={},
                          capture_output=True, check=True, timeout=20)
    require(not proc.stderr)
    return load(proc.stdout)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--binary", type=Path)
    a = p.parse_args()
    fixed = expectation()
    report = {}
    for project, scope in fixed.items():
        rows = []
        for row in scope["rows"]:
            if a.binary is not None:
                source = copy.deepcopy(scope["snapshot"])
                source["source_utc_hour_observation"] = row["observation"]
                actual = evaluate(a.binary.resolve(), source)
                equal(actual.pop("source_utc_hour_usage"), row["usage"])
                equal(actual["decisions"][0]["action"], row["expected_action"])
                legacy = copy.deepcopy(scope["snapshot"])
                legacy["created_last_hour"] = row["usage"]["created_this_hour"]
                equal(actual, evaluate(a.binary.resolve(), legacy))
            rows.append(dict(created=row["usage"]["created_this_hour"], action=row["expected_action"]))
        report[project] = rows
    print(json.dumps(dict(source_only=a.binary is None, scoped_synthetic_ledger=True,
                          actual_remote_operations=0, ordinary_cases=10, results=report), indent=2))


if __name__ == "__main__":
    main()
