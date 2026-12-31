#!/usr/bin/env python3
"""Matched Linux native CLI cost for a plain npm group across many manifests.

No package manager, worktree write, registry or server. Every observation
starts a fresh process. Separate the first pair from repeated launches;
neither resets the kernel file cache or represents a resident worker.
"""

import argparse
import json
from pathlib import Path
import tempfile

from compare import load, normalize, require
from group_cost_benchmark import latency
from public_npm_operator_cost import child, digest, encode
from public_performance import executable, launch_control, verify_executable


SHAPES = {"one": [512], "two": [256] * 2, "eight": [64] * 8,
          "many": [16] * 32, "uneven": [1, 255, 255, 1],
          "small": [1, 2, 1]}


def fixture(widths):
    """Build source and expected edits independently of the two binaries."""
    files, result, releases, updates = {}, {}, {}, []
    for i, width in enumerate(widths):
        path = f"clients/app-{i:02d}/package.json"
        body = {"name": f"client-{i}", "private": True, "description": "keep ^1.0.0 unchanged",
                "dependencies": {}, "devDependencies": {}}
        # Repeat names across different files but never within one file.
        # Descending byte order differs from planner order. Include npm:
        # aliases and CRLF to exercise exact spans as well as ordinary pins.
        declarations = []
        for j in reversed(range(width)):
            name = f"example-{j:04d}"
            alias = j % 5 == 4
            key = f"local-{j}" if alias else name
            prefix = ("^", "~", "")[(i + j) % 3]
            label = f"npm:{name}@" if alias else ""
            section = "dependencies" if j % 2 == 0 else "devDependencies"
            body[section][key] = label + prefix + "1.0.0"
            releases["npm:" + name] = ["1.0.0", "1.0.12"]
            updates.append(("npm", "npm", name, prefix + "1.0.0", path, prefix + "1.0.12"))
            declarations.append((section, key, label + prefix + "1.0.12"))
        eol = "\r\n" if i % 2 else "\n"
        files[path] = json.dumps(body, indent=2).replace("\n", eol) + eol
        for section, key, value in declarations:
            body[section][key] = value
        result[path] = json.dumps(body, indent=2).replace("\n", eol) + eol
    return encode({"files": files, "releases": releases,
                   "config": "{groupName:'weekly',rangeStrategy:'bump'}"}), result, sorted(updates)


def verify_plan(raw, updates):
    groups, warnings = normalize(load(raw), reference=False, require_checked_files=True)
    require(not warnings and groups == {("weekly", tuple(updates)): 1})


def paired(binaries, widths, rounds, offset):
    data, expected, updates = fixture(widths)
    plan_digest = None
    patch_digest = None
    rows = []
    with tempfile.TemporaryDirectory() as work:
        for number in range(rounds + 1):
            order = list(binaries)
            if (number + offset) % 2:
                order.reverse()
            pair = {"order": order}
            for label in order:
                binary = str(binaries[label][0])
                if number == 0:
                    plan, _ = child([binary, "plan"], work, {}, data, False)
                    verify_plan(plan, updates)
                    if plan_digest is None:
                        plan_digest = digest(plan)
                    require(plan_digest == digest(plan))
                raw, metrics = child([binary, "patch", "weekly"], work, {}, data, False)
                require(load(raw) == expected)
                if patch_digest is None:
                    patch_digest = digest(raw)
                require(patch_digest == digest(raw) == metrics["stdout_sha256"])
                pair[label] = metrics
            rows.append(pair)
    summary = {}
    for label in binaries:
        measurements = [pair[label] for pair in rows[1:]]
        summary[label] = dict(**latency(measurements),
                              total_cpu_seconds=sum(r["user_seconds"] + r["system_seconds"]
                                                    for r in measurements),
                              peak_child_rss_kib=max(r["peak_rss_kib"] for r in measurements))
    return dict(files=len(widths), updates=len(updates), input_sha256=digest(data),
                plan_stdout_sha256=plan_digest, patch_stdout_sha256=patch_digest,
                first=rows[0], repeated=rows[1:], summary=summary)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--before", type=Path, required=True)
    p.add_argument("--after", type=Path, required=True)
    p.add_argument("--rounds", type=int, choices=[2, 4, 8, 12, 20], default=8)
    p.add_argument("--case", choices=list(SHAPES))
    args = p.parse_args()
    binaries = {"before": executable(args.before), "after": executable(args.after)}
    require(binaries["before"][1] != binaries["after"][1])
    cases = {}
    launch_rss = launch_control()
    for index, (name, widths) in enumerate(SHAPES.items()):
        if args.case is None or name == args.case:
            cases[name] = paired(binaries, widths, args.rounds, index)
    for binary, _, version in binaries.values():
        verify_executable(binary, version)
    print(json.dumps(dict(schema=1, scope="offline_multipart_npm_patch",
                          rounds=args.rounds, launch_control_peak_rss_kib=launch_rss,
                          binary_sha256={k: v[1] for k, v in binaries.items()}, cases=cases),
                     sort_keys=True))


if __name__ == "__main__":
    main()
