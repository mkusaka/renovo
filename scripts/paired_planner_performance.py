"""Pair exact native builds on frozen offline public and mixed planner workloads."""
import argparse
from contextlib import ExitStack
import hashlib
import json
import math
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile

from compare import load
from parallel_memory import audited, mixed_case, observe_integral
from public_performance import executable, verify_executable
from rollout_shadow import PUBLIC_SHADOW_LIMITS, PUBLIC_SHADOW_PIN, bind, corpus, inventory
from scale_gate import fixture, dense_fixture, verify, verify_dense
from shadow import OUTPUT_LIMIT, audit_with_digest


def require(value, reason):
    if not value:
        raise ValueError(reason)


def public_cases(directory, builds):
    approved, pins = inventory(directory, *PUBLIC_SHADOW_LIMITS)
    require(approved == dict(cases=16, sha256=PUBLIC_SHADOW_PIN), "public corpus pin")
    cases = []
    for index, ((data, reference), pin) in enumerate(zip(corpus(directory), pins, strict=True)):
        require(bind(data, reference) == pin, "public pair drift")
        digests = []
        for target in (builds if index % 2 == 0 else tuple(reversed(builds))):
            row, digest = audit_with_digest(data, load(reference), str(target), 1, *PUBLIC_SHADOW_LIMITS)
            require(not row["differences"] and not row["warnings"] and not row["over_budget"], "public reference mismatch")
            digests.append(digest)
        require(digests[0] == digests[1], "public report bytes differ")
        cases.append((f"public-{index:02}", data, digests[0], None))
    require(inventory(directory, *PUBLIC_SHADOW_LIMITS) == (approved, pins), "public corpus changed")
    return cases


def large_cases(builds):
    mixed_a, audit_a = mixed_case(4096, True)
    mixed_b, audit_b = mixed_case(4096, False)
    definitions = [
        ("sparse", fixture(4096), verify),
        ("dense", dense_fixture(4096), verify_dense),
        ("mixed-colocated", mixed_a, audit_a),
        ("mixed-separated", mixed_b, audit_b),
    ]
    results = []
    for index, (name, data, check) in enumerate(definitions):
        digests = [audited(target, data, check, 4096)[1].hex()
                   for target in (builds if index % 2 == 0 else tuple(reversed(builds)))]
        require(digests[0] == digests[1], "scale report bytes differ")
        results.append((name, data, digests[0], 4096))
    return results


def profile(binary, cases, max_rss=65536, max_total=196608):
    require(len(cases) in (1, 4), "invalid profile size")
    with ExitStack() as stack:
        fds = []
        for _, data, _, _ in cases:
            file = stack.enter_context(tempfile.TemporaryFile())
            file.write(data)
            file.flush()
            fds.append(file.fileno())
        raw = subprocess.run(
            [sys.executable, "-I", "-S", "-B", str(Path(__file__).with_name("benchmark.py")),
             "--profile-usage", str(binary), "plan", str(OUTPUT_LIMIT), *map(str, fds)],
            pass_fds=fds, env={}, stdin=subprocess.DEVNULL, capture_output=True, timeout=90, check=True,
        )
    require(not raw.stderr, "unexpected launcher diagnostics")
    result = load(raw.stdout)
    rows = result["rows"]
    require(isinstance(rows, list) and len(rows) == len(cases), "profile count")
    for row, (name, _, digest, _) in zip(rows, cases, strict=True):
        require(row["report_sha256"] == digest, "profile report drift")
        row["case"] = name
        require(0 < row["wall_ns"] <= 5_000_000_000
                and row["end_ns"] - row["start_ns"] == row["wall_ns"]
                and 0 < row["child_max_rss_kib"] <= max_rss
                and row["child_cpu_seconds"] >= 0
                and row["child_user_seconds"] >= 0 and row["child_system_seconds"] >= 0
                and abs(row["child_user_seconds"] + row["child_system_seconds"] - row["child_cpu_seconds"]) <= 1e-9
                and row["child_input_blocks"] >= 0 and row["child_output_blocks"] >= 0
                and 0 < row["report_bytes"] <= OUTPUT_LIMIT, "profile budgets")
    require(sum(r["child_max_rss_kib"] for r in rows) <= max_total, "combined peak budget")
    require(result["batch_wall_ns"] == max(r["end_ns"] for r in rows) - min(r["start_ns"] for r in rows)
            and result["batch_wall_ns"] > 0, "batch wall accounting")
    result["input_bytes"] = sum(len(case[1]) for case in cases)
    counts = [case[3] for case in cases]
    result["updates"] = sum(counts) if all(x is not None for x in counts) else None
    return result


def summarize(batches):
    rows = [row for batch in batches for row in batch["rows"]]
    times = sorted(row["wall_ns"] / 1_000_000 for row in rows)
    span = sum(batch["batch_wall_ns"] for batch in batches) / 1_000_000_000
    result = dict(
        plans=len(rows), batches=len(batches), total_batch_wall_seconds=span,
        plans_per_second=len(rows) / span, latency_median_ms=median(times),
        latency_p95_ms=times[math.ceil(0.95 * len(times)) - 1], latency_max_ms=times[-1],
        peak_child_rss_kib=max(row["child_max_rss_kib"] for row in rows),
        max_sum_individual_peaks_kib=max(sum(row["child_max_rss_kib"] for row in batch["rows"]) for batch in batches),
        cpu_seconds=sum(row["child_cpu_seconds"] for row in rows),
        user_seconds=sum(row["child_user_seconds"] for row in rows),
        system_seconds=sum(row["child_system_seconds"] for row in rows),
        block_input_operations=sum(row["child_input_blocks"] for row in rows),
        block_output_operations=sum(row["child_output_blocks"] for row in rows),
        snapshot_bytes=sum(batch["input_bytes"] for batch in batches),
        report_bytes=sum(row["report_bytes"] for row in rows),
        noop_child_peak_rss_kib=max(batch["noop_child_peak_rss_kib"] for batch in batches),
    )
    if all(batch["updates"] is not None for batch in batches):
        result["updates_per_second"] = sum(batch["updates"] for batch in batches) / span
    return result


def summarize_area(rounds):
    width4 = [row["by_active_count"]["4"] for row in rounds if "4" in row["by_active_count"]]
    require(all(row["observed_child_ns"] > 0 for row in rounds), "no valid sampled memory interval")
    result = dict(
        sample_rounds=len(rounds), valid_child_samples=sum(row["valid_child_samples"] for row in rounds),
        observed_child_seconds=sum(row["observed_child_ns"] for row in rounds) / 1_000_000_000,
        max_sample_gap_ms=max(row["max_sample_gap_ns"] for row in rounds) / 1_000_000,
        sampled_rss_gib_seconds=sum(row["sampled_rss_gib_seconds"] for row in rounds),
        sampled_pss_gib_seconds=sum(row["sampled_pss_gib_seconds"] for row in rounds),
        full_width_sweeps=sum(row["complete_sweeps"] for row in width4),
        full_width_rounds=len(width4),
    )
    for kind in ("rss", "pss"):
        result[f"sampled_mean_child_{kind}_kib"] = (
            result[f"sampled_{kind}_gib_seconds"] * (1 << 20) / result["observed_child_seconds"])
    if width4:
        for metric in ("sampled_peak_sum_rss_kib", "sampled_peak_sum_pss_kib"):
            result[metric] = max(row[metric] for row in width4)
    return result


def measure(directory, baseline, candidate, baseline_pin, candidate_pin, *, rounds=4, sample_rounds=2):
    require(1 <= rounds <= 10 and 1 <= sample_rounds <= 5, "round limits")
    first, before, first_version = executable(baseline)
    second, after, second_version = executable(candidate)
    require((before, after) == (baseline_pin, candidate_pin) and before != after, "binary pins")
    builds = {"baseline": first, "candidate": second}
    serial_public = public_cases(directory, (first, second))
    synthetic = large_cases((first, second))
    phases = ("public_serial", "large_serial", "public_four", "large_four")
    results = {label: {phase: [] for phase in phases} for label in builds}
    first_round = {}
    for round_no in range(rounds):
        order = tuple(builds) if round_no % 2 == 0 else tuple(reversed(builds))
        for label in order:
            binary = builds[label]
            measured = {
                "public_serial": [profile(binary, [case]) for case in serial_public],
                "large_serial": [profile(binary, [case]) for case in synthetic],
                "public_four": [profile(binary, serial_public[i:i+4]) for i in range(0, 16, 4)],
                "large_four": [profile(binary, synthetic)],
            }
            for phase, rows in measured.items():
                results[label][phase].extend(rows)
            if round_no == 0:
                first_round[label] = {phase: summarize(rows) for phase, rows in measured.items()}
    # A separate sampled phase cannot be conflated with unsampled throughput,
    # and cannot extrapolate an unobserved pre/post-exit memory lifetime.
    memory = {label: [] for label in builds}
    for round_no in range(sample_rounds):
        order = tuple(builds) if round_no % 2 == 0 else tuple(reversed(builds))
        for label in order:
            memory[label].append(observe_integral(builds[label], [
                (data, bytes.fromhex(digest)) for _, data, digest, _ in synthetic
            ]))
    verify_executable(first, first_version)
    verify_executable(second, second_version)
    approved, pins = inventory(directory, *PUBLIC_SHADOW_LIMITS)
    require(approved == dict(cases=16, sha256=PUBLIC_SHADOW_PIN) and len(pins) == 16, "final corpus identity")
    return dict(schema=1, binary_sha256={"baseline": before, "candidate": after}, rounds=rounds,
                fixtures=[dict(name=name, input_sha256=hashlib.sha256(data).hexdigest(), report_sha256=digest)
                          for name, data, digest, _ in serial_public + synthetic],
                first_measured_round=first_round,
                unsampled={label: {phase: summarize(rows) for phase, rows in values.items()}
                           for label, values in results.items()},
                separately_sampled_large_four={label: summarize_area(rows) for label, rows in memory.items()})


def summarize_case_rows(rows):
    """Keep concurrent child latency separate from the aggregate batch span."""
    values = sorted(row["wall_ns"] / 1_000_000 for row in rows)
    return dict(samples=len(rows), latency_median_ms=median(values),
                latency_p95_ms=values[math.ceil(0.95*len(values))-1],
                latency_max_ms=values[-1],
                cpu_seconds=sum(row["child_cpu_seconds"] for row in rows),
                user_seconds=sum(row["child_user_seconds"] for row in rows),
                system_seconds=sum(row["child_system_seconds"] for row in rows),
                peak_child_rss_kib=max(row["child_max_rss_kib"] for row in rows))


def focus_large_four(baseline, candidate, baseline_pin, candidate_pin, *, rounds=8):
    """Retest the identical batch with raw per-child/per-round accounting."""
    require(2 <= rounds <= 16 and rounds % 2 == 0, "balanced focus rounds")
    first, before, first_version = executable(baseline)
    second, after, second_version = executable(candidate)
    require((before, after) == (baseline_pin, candidate_pin) and before != after, "binary pins")
    builds = {"baseline": first, "candidate": second}
    synthetic = large_cases((first, second))
    raw = []
    by_build = {label: [] for label in builds}
    for round_no in range(rounds):
        order = tuple(builds) if round_no % 2 == 0 else tuple(reversed(builds))
        record = dict(round=round_no + 1, order=order)
        for label in order:
            batch = profile(builds[label], synthetic)
            record[label] = batch
            by_build[label].append(batch)
        raw.append(record)
        verify_executable(first, first_version)
        verify_executable(second, second_version)
    metrics = {}
    for label, batches in by_build.items():
        by_case = {name: [] for name, _, _, _ in synthetic}
        for batch in batches:
            for row in batch["rows"]:
                by_case[row["case"]].append(row)
        metrics[label] = dict(aggregate=summarize(batches),
                              per_case={key: summarize_case_rows(rows) for key, rows in by_case.items()})
    return dict(schema=1, workload="large-four-only", binary_sha256={"baseline": before, "candidate": after},
                fixtures=[dict(name=name, input_sha256=hashlib.sha256(data).hexdigest(), report_sha256=digest)
                          for name, data, digest, _ in synthetic],
                paired_rounds=raw, summary=metrics)


def balanced_separated_order(round_no):
    builds = ("baseline", "candidate") if round_no % 2 == 0 else ("candidate", "baseline")
    phases = ("serial", "four") if (round_no // 2) % 2 == 0 else ("four", "serial")
    return builds, phases


def focus_separated(baseline, candidate, baseline_pin, candidate_pin, input_pin, report_pin, *, rounds=12):
    """Isolate the exact prior mixed-separated workload, serial and four identical children."""
    require(4 <= rounds <= 16 and rounds % 4 == 0, "balanced separated rounds")
    first, before, first_version = executable(baseline)
    second, after, second_version = executable(candidate)
    require((before, after) == (baseline_pin, candidate_pin) and before != after, "binary pins")
    builds = {"baseline": first, "candidate": second}
    data, check = mixed_case(4096, False)
    require(hashlib.sha256(data).hexdigest() == input_pin, "mixed separated input pin")
    for target in builds.values():
        require(audited(target, data, check, 4096)[1].hex() == report_pin,
                "mixed separated report pin")
    case = ("mixed-separated", data, report_pin, 4096)
    raw = []
    by_build = {label: {"serial": [], "four": []} for label in builds}
    for round_no in range(rounds):
        order, phases = balanced_separated_order(round_no)
        record = dict(round=round_no + 1, build_order=order, phase_order=phases)
        for label in order:
            record[label] = {}
            for phase in phases:
                batch = profile(builds[label], [case] * (1 if phase == "serial" else 4))
                record[label][phase] = batch
                by_build[label][phase].append(batch)
        raw.append(record)
        verify_executable(first, first_version)
        verify_executable(second, second_version)
    return dict(schema=1, workload="mixed-separated-isolation", binary_sha256={"baseline": before, "candidate": after},
                fixture=dict(name=case[0], input_sha256=input_pin, report_sha256=report_pin),
                paired_rounds=raw,
                summary={label: {phase: summarize(batches) for phase, batches in phases.items()}
                         for label, phases in by_build.items()})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("public_shadow", type=Path)
    parser.add_argument("--baseline", type=Path, required=True)
    parser.add_argument("--candidate", type=Path, required=True)
    parser.add_argument("--baseline-digest", required=True)
    parser.add_argument("--candidate-digest", required=True)
    parser.add_argument("--rounds", type=int, default=4)
    parser.add_argument("--sample-rounds", type=int, default=2)
    focus = parser.add_mutually_exclusive_group()
    focus.add_argument("--focus-large-four", action="store_true",
                       help="balanced unsampled repeat of the four large cases only, emitting raw per-round accounting")
    focus.add_argument("--focus-separated", action="store_true",
                       help="isolate the exact mixed-separated case in serial and four identical children")
    parser.add_argument("--focus-input-digest")
    parser.add_argument("--focus-report-digest")
    args = parser.parse_args()
    try:
        if args.focus_separated:
            require(args.focus_input_digest and args.focus_report_digest, "reviewed prior case pins")
            result = focus_separated(args.baseline, args.candidate, args.baseline_digest,
                                     args.candidate_digest, args.focus_input_digest, args.focus_report_digest,
                                     rounds=args.rounds)
        elif args.focus_large_four:
            require(args.focus_input_digest is None and args.focus_report_digest is None, "unused case pins")
            result = focus_large_four(args.baseline, args.candidate, args.baseline_digest,
                                      args.candidate_digest, rounds=args.rounds)
        else:
            require(args.focus_input_digest is None and args.focus_report_digest is None, "unused case pins")
            result = measure(args.public_shadow, args.baseline, args.candidate,
                             args.baseline_digest, args.candidate_digest,
                             rounds=args.rounds, sample_rounds=args.sample_rounds)
        print(json.dumps(result, sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, RuntimeError, subprocess.SubprocessError):
        parser.exit(1, "Paired native planner measurement failed; no partial result.\n")


if __name__ == "__main__":
    main()
