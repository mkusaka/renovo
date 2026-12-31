#!/usr/bin/env python3
"""Native-only paired pre/post canonical npm range-batch candidate comparison.

The same synthetic direct fixtures independently matched pinned original
source earlier. Recheck their frozen snapshot identity, all prior
normalized results and each actual native CLI stage's emitted bytes.
Measured pairs compare native against native, not a new upstream result.
"""
import argparse
from contextlib import nullcontext
import gzip
import json
from pathlib import Path
import sys

from compare import load, require
from group_cost_benchmark import Checkpoint, HZ, MAX_GAP_NS, SAMPLE_INTERVAL, ignore_event, latency
from public_corpus import read_files
from public_npm_operator_cost import digest, operator_task, prepare_case, summarize, synthetic_case
from public_npm_oracle import INVENTORY
from public_performance import executable, launch_control, verify_executable

EVIDENCE = Path(__file__).resolve().parents[1] / "docs/benchmark-evidence"
COUNTS = (32, 128, 512)
STAGES = ("extract", "plan", "patch")
PRIOR_SHA = "0ab144e68ec02aea3377774103a1b131bb501b5c8369b5d09b187996cd270217"
PRIOR_SOURCE = "6fc215d2d50e4aee43bd3cd30bdb33f915c98e7d229c3783d59a8960a44df122"
INDEX_SHA = "8ea28549592d5828b810129f1b0766bdafc90300239cad6eed57ccb5ac86703f"


def pinned_case(count, case, evidence=EVIDENCE):
    index_raw = (evidence / "repaired-cold-npm-evidence.json").read_bytes()
    require(digest(index_raw) == INDEX_SHA)
    index = load(index_raw)
    require(index["raw_checkpoint_matches_final_all_pairs"] is True)
    name = f"repaired-cold-npm-synthetic-{count}.result.json.gz"
    raw = gzip.decompress((evidence / name).read_bytes())
    recorded = index["files"][name]
    require(len(raw) == recorded["raw_bytes"] and digest(raw) == recorded["decompressed_sha256"])
    prior = load(raw)
    require(prior["scope"] == "synthetic_direct_npm_cold_operator_scale"
            and prior["native_sha256"] == PRIOR_SHA
            and prior["synthetic_roster"]["selected_count"] == count)
    key = f"synthetic-direct-{count}:bump_both"
    require(set(prior["cases"]) == {key})
    row = prior["cases"][key]
    require(all(row[k] == value for k, value in case[0].items()))
    expected = row["normalized_report_sha256"]
    require(isinstance(expected, str) and len(expected) == 64)
    for phase, count_rows in (("unsampled", 4), ("sampled", 2)):
        for side in ("renovate", "renovo"):
            actual = row[phase]["raw"][side]
            require(len(actual) == count_rows and all(x["normalized_report_sha256"] == expected for x in actual))
    return expected


def stage_summary(rows):
    require(rows and all(r["child_count"] == len(STAGES) == len(r["children"]) for r in rows))
    return {
        stage: dict(
            wall=latency([r["children"][i] for r in rows]),
            total_cpu_seconds=sum(r["children"][i]["user_seconds"] + r["children"][i]["system_seconds"] for r in rows),
            largest_child_peak_rss_kib=max(r["children"][i]["peak_rss_kib"] for r in rows),
            output_bytes=sum(r["children"][i]["output_bytes"] for r in rows),
        ) for i, stage in enumerate(STAGES)
    }


def stage_output(row):
    require(row["child_count"] == len(STAGES) == len(row["children"]))
    values = [c["stdout_sha256"] for c in row["children"]]
    require(all(isinstance(x, str) and len(x) == 64 and all(c in "0123456789abcdef" for c in x) for x in values))
    return dict(zip(STAGES, values, strict=True))


def benchmark(args, emit=ignore_event):
    before, before_sha, before_stat = executable(args.before_binary)
    after, after_sha, after_stat = executable(args.after_binary)
    require(before_sha == args.before_sha256 == PRIOR_SHA and after_sha == args.after_sha256 != before_sha)
    require(args.before_source == PRIOR_SOURCE and args.after_source != PRIOR_SOURCE and len(args.after_source) == 64
            and all(c in "0123456789abcdef" for c in args.after_source))
    inventory = load(INVENTORY.read_bytes())
    require(len(inventory) == 4)
    corpora = {}
    for name, entry in sorted(inventory.items()):
        require(name.isascii() and name.replace("-", "").isalnum())
        corpora[name] = read_files(args.corpus / name, entry["files"])
    cases = {}
    for count in COUNTS:
        files, roster = synthetic_case(corpora, count)
        case = prepare_case(files, "bump", False)
        expected = pinned_case(count, case)
        cases[count] = (files, roster, case, expected)
    result = dict(schema=1, scope="native_only_canonical_npm_batch_pre_post",
                  before_sha256=before_sha, after_sha256=after_sha,
                  before_source=args.before_source, after_source=args.after_source,
                  prior_actual_same_observable_reference=True, cases={})
    if args.preflight_only:
        result["preflight_only"] = True
        result["cases"] = {str(k): dict(**v[2][0], normalized_report_sha256=v[3], roster=v[1])
                           for k, v in cases.items()}
        return result
    result.update(noop_child_peak_rss_kib=launch_control(), sample_interval_ms=SAMPLE_INTERVAL*1000,
                  max_sample_gap_ns=MAX_GAP_NS, clock_ticks_per_second=HZ)
    emit("verified_before", before_sha256=before_sha, after_sha256=after_sha)
    binaries = {"before": before, "after": after}
    for index, (count, (files, roster, case, expected)) in enumerate(cases.items()):
        key = f"synthetic-direct-{count}:bump_both"
        output_hashes = None
        phases = {}
        for sampled, rounds in ((False, args.rounds), (True, args.sample_rounds)):
            phase = "sampled" if sampled else "unsampled"
            rows = {side: [] for side in binaries}
            for i in range(rounds):
                order = tuple(binaries)[::(1 if (i+index)%2 == 0 else -1)]
                emit("pair_started", case=key, phase=phase, round=i+1, order=order)
                outputs = {}
                for side in order:
                    observed, row = operator_task("renovo", case, files, binaries[side], None, None, sampled)
                    require(row["normalized_report_sha256"] == expected and len(observed["changes"]) == count)
                    exact = stage_output(row)
                    require(output_hashes is None or exact == output_hashes)
                    output_hashes = exact
                    rows[side].append(row)
                    outputs[side] = observed
                require(outputs["before"] == outputs["after"])
                emit("pair_completed", case=key, phase=phase, round=i+1, order=order,
                     rows={side: values[-1] for side, values in rows.items()})
            phases[phase] = dict(raw=rows, summary={
                side: dict(**summarize(values, sampled), stages=stage_summary(values))
                for side, values in rows.items()
            })
        result["cases"][key] = dict(**case[0], normalized_report_sha256=expected,
                                   native_stage_stdout_sha256=output_hashes, roster=roster, **phases)
        emit("case_completed", case=key)
    require(all(pinned_case(count, v[2]) == v[3] for count, v in cases.items()))
    require(all(read_files(args.corpus / name, inventory[name]["files"]) == files
                for name, files in corpora.items()))
    verify_executable(before, before_stat)
    verify_executable(after, after_stat)
    emit("verified_after")
    emit("completed", cases=list(result["cases"]))
    return result


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("corpus", type=Path)
    p.add_argument("--before-binary", type=Path, required=True)
    p.add_argument("--after-binary", type=Path, required=True)
    p.add_argument("--before-sha256", required=True)
    p.add_argument("--after-sha256", required=True)
    p.add_argument("--before-source", required=True)
    p.add_argument("--after-source", required=True)
    p.add_argument("--rounds", type=int, choices=(4, 6, 8), default=8)
    p.add_argument("--sample-rounds", type=int, choices=(2, 4), default=2)
    mode = p.add_mutually_exclusive_group()
    mode.add_argument("--checkpoint", type=Path)
    mode.add_argument("--preflight-only", action="store_true")
    args = p.parse_args()
    if sys.platform != "linux":
        p.error("Linux child accounting required")
    try:
        with (Checkpoint(args.checkpoint) if args.checkpoint else nullcontext()) as recorder:
            print(json.dumps(benchmark(args, recorder.record if recorder else ignore_event), indent=2, sort_keys=True))
    except (KeyError, TypeError, ValueError, OSError):
        p.exit(1, "Native-only canonical npm pair comparison failed\n")


if __name__ == "__main__":
    main()
