"""Compare matched workspace bursts using the repository's existing fixtures."""
import argparse
import json
from pathlib import Path
from statistics import median
import subprocess
import sys

from parallel_memory import audited
from public_performance import executable, verify_executable
from scale_gate import concurrent_batch
from workspace_scale import OUTPUT_LIMIT, check_ownership, ownership


def summary(values):
    return dict(min=min(values), median=median(values), max=max(values))


def measure(baseline, candidate, rounds):
    if type(rounds) is not int or not 1 <= rounds <= 10:
        raise ValueError("invalid round count")
    profiles = ("pnpm-age", "mixed-internal", "wide", "dense")
    inputs = [ownership(profile) for profile in profiles]
    builds = {"baseline": executable(baseline), "candidate": executable(candidate)}
    expected = None
    for binary, _, _ in builds.values():
        cases = [audited(binary, data, check_ownership, profile, count, declarations)
                 for profile, (data, count, declarations) in zip(profiles, inputs, strict=True)]
        if expected is not None and expected != cases:
            raise ValueError("build reports differ")
        expected = cases
    mixed = [(data, digest.hex()) for data, digest in expected]
    workloads = {"mixed": mixed, "pnpm_age_burst": mixed[:1] * 4}
    results = {}
    for name, cases in workloads.items():
        readings = {label: [] for label in builds}
        for index in range(rounds):
            for label in tuple(builds)[::(-1 if index % 2 else 1)]:
                binary, _, version = builds[label]
                row = concurrent_batch(binary, cases, 65536, max_total_kib=196608,
                                       max_concurrent_ms=2000, output_limit=OUTPUT_LIMIT)
                verify_executable(binary, version)
                readings[label].append(row)
        results[name] = {
            label: {key: summary([row[key] for row in rows])
                    for key in ("sum_child_peaks_kib", "slowest_ms")}
            for label, rows in readings.items()
        }
    return dict(rounds=rounds, builds={label: digest for label, (_, digest, _) in builds.items()},
                profiles=list(profiles), report_sha256=[digest.hex() for _, digest in expected],
                results=results)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--rounds", type=int, choices=range(1, 11), default=5)
    args = parser.parse_args()
    if sys.platform != "linux":
        parser.error("requires Linux")
    try:
        report = measure(args.baseline, args.candidate, args.rounds)
    except (KeyError, OSError, RuntimeError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "Workspace burst comparison failed.\n")
    print(json.dumps(report, sort_keys=True))
