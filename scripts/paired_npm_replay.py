#!/usr/bin/env python3
"""Time production npm patch reconstruction only, not fresh CLI startup.

For each case, first check both actual CLI plans and patches against the
independent fixture. Run the same group through each Rust example; it
checks every result before emitting the full timing vector. Summaries
use one per-process mean per side, not individual calls as replicates.
"""
import argparse
import json
import math
from pathlib import Path
import statistics
import tempfile

from paired_npm_multifile import (
    SHAPES, child, digest, encode, executable, fixture, load, require, verify_executable, verify_plan,
)

CALLS = {"small": 512, "one": 16, "two": 1}


def update_key(update):
    dep = update["dep"]
    return (dep["file"], dep["manager"], dep["datasource"], dep["name"],
            dep["current"], update["next"])


def payload(data, expected, updates, plan, iterations):
    verify_plan(plan, updates)
    group, = load(plan)["groups"]
    rows = [row for job in group["jobs"] for row in job["updates"]]
    # The fixtures use one npm job per path in planner order. Do not sort
    # the observed group to make a different CLI result look equivalent.
    require(len(rows) == len(updates) and rows == sorted(rows, key=update_key))
    return encode(dict(files=load(data)["files"], expected=expected, iterations=iterations,
                       group=dict(name=group["name"], updates=rows)))


def checked_samples(raw, expected, count):
    report = load(raw)
    require(set(report) == {"patch", "samples_ns"} and report["patch"] == expected)
    values = report["samples_ns"]
    require(isinstance(values, list) and len(values) == count)
    require(all(type(ns) is int and ns > 0 for ns in values))
    return values


def summarize(pairs):
    result = {}
    means = {}
    for side in ("before", "after"):
        values = [statistics.mean(pair[side]) / 1000 for pair in pairs]
        means[side] = values
        result[side] = dict(median_us=statistics.median(values),
                            p95_us=sorted(values)[math.ceil(.95 * len(values)) - 1])
    changes = [a - b for b, a in zip(means["before"], means["after"], strict=True)]
    result.update(median_paired_change_us=statistics.median(changes),
                  faster_pairs=sum(v < 0 for v in changes), pairs=len(pairs))
    return result


def case(cli, probes, name, rounds, offset):
    data, expected, updates = fixture(SHAPES[name])
    count = CALLS[name]
    with tempfile.TemporaryDirectory() as work:
        def run(binary, args, blob):
            return child([str(binary[0]), *args], work, {}, blob, False)[0]

        plans, patches = [], []
        for binary in cli.values():
            plans.append(run(binary, ["plan"], data))
            patches.append(run(binary, ["patch", "weekly"], data))
        require(plans[0] == plans[1] and patches[0] == patches[1] and load(patches[0]) == expected)
        trial = payload(data, expected, updates, plans[0], count)
        pairs = []
        for index in range(rounds):
            order = list(probes)
            if (index + offset) % 2:
                order.reverse()
            pair = {"order": order}
            for side in order:
                raw = run(probes[side], [], trial)
                pair[side] = checked_samples(raw, expected, count)
            pairs.append(pair)
    return dict(input_sha256=digest(data), plan_stdout_sha256=digest(plans[0]),
                patch_stdout_sha256=digest(patches[0]), trial_sha256=digest(trial),
                expected_files_sha256=digest(encode(expected)), iterations=count,
                pairs=pairs, summary=summarize(pairs))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for kind in ("cli", "probe"):
        for label in ("before", "after"):
            parser.add_argument(f"--{label}-{kind}", type=Path, required=True)
    parser.add_argument("--rounds", type=int, choices=[2, 8, 12, 20], default=12)
    args = parser.parse_args()
    builds, identities = {}, {}
    for kind in ("cli", "probe"):
        pair = {label: executable(getattr(args, f"{label}_{kind}")) for label in ("before", "after")}
        require(pair["before"][1] != pair["after"][1])
        builds[kind] = pair
        identities[kind] = {k: v[1] for k, v in pair.items()}
    results = {name: case(builds["cli"], builds["probe"], name, args.rounds, index)
               for index, name in enumerate(CALLS)}
    for pair in builds.values():
        for binary, _, version in pair.values():
            verify_executable(binary, version)
    print(json.dumps(dict(schema=1, scope="direct_npm_reconstruct_with", rounds=args.rounds,
                          binary_sha256=identities, cases=results), sort_keys=True))


if __name__ == "__main__":
    main()
