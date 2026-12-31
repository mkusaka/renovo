#!/usr/bin/env python3
"""Cold equivalent pinned npm manager/operator tasks, not a registry or warm worker.

Each case is one public manifest/lock + one mode/frozen synthetic catalog.
Upstream runs the actual existing manager/extract/lookup/edit source once;
native runs its own actual extract/plan/manifest-patch CLI entry points.
Only declaration/changes/new manifest digest are common output. No install,
project execution, network, lock regeneration, SCM or remote writer.
"""
import argparse
from contextlib import nullcontext
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

from benchmark import wait_for_plan
from compare import REVISION, load, require, unique
from group_cost_benchmark import Checkpoint, HZ, MAX_GAP_NS, SAMPLE_INTERVAL, Observer, ignore_event, latency, observed_area
from groups_oracle import verify
from public_corpus import read_files
from public_npm_oracle import INVENTORY, LOCK, MANIFEST, PROBE, inputs
from public_performance import executable, launch_control, verify_executable
from workspace_scale import OUTPUT_LIMIT

# Pinned original source logger defers messages before initialization and
# emits this one fixed note (renovate-logger.ts). Existing source-probe
# scope does not initialize its application logger. Only this exact notice
# is tolerated for the original worker, never for native or arbitrary stderr.
LOGGER_NOT_INITIALIZED = ("⚠️ NOTE ⚠️: Renovate's logger has not yet been initialized. If you see no other output, this is a bug\n").encode()


def stderr_class(raw, upstream):
    if not raw:
        return "empty"
    require(upstream and raw == LOGGER_NOT_INITIALIZED)
    return "pinned_uninitialized_logger_notice"


def encode(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":")).encode()


def digest(value):
    return hashlib.sha256(value).hexdigest()


def probe_source(mode, locked_only):
    require(mode in ("auto", "bump") and type(locked_only) is bool)
    # Specialize only the two existing fixture loops. No rewriting of
    # actual source functions, branch selection, output or assertions.
    old_mode = "for(const mode of ['auto','bump']){"
    old_floor = "for(const floor of [false,true]){"
    require(PROBE.count(old_mode) == PROBE.count(old_floor) == 1)
    return PROBE.replace(old_mode, f"for(const mode of [{json.dumps(mode)}]){{").replace(
        old_floor, f"for(const floor of [{'false' if locked_only else 'true'}]){{")


def prepare_case(files, mode, locked_only):
    package, records = load(files[MANIFEST].encode()), load(files[LOCK].encode())["packages"]
    declarations = [[key, name, value, records["node_modules/" + name]["version"]]
                    for key in ("dependencies", "devDependencies") for name, value in package[key].items()]
    # This input construction is the existing independent reviewed oracle;
    # the measured upstream output must still match every full declaration.
    snapshot, rows = inputs(files, {"inputs": declarations}, mode, locked_only)
    require(len(rows) == len(declarations) and declarations)
    source = probe_source(mode, locked_only)
    upstream_data, native_data = encode([files]), encode(snapshot)
    key = mode + ("_locked" if locked_only else "_both")
    info = dict(mode=mode, locked_only=locked_only, declarations=len(declarations),
                upstream_input_sha256=digest(upstream_data), native_input_sha256=digest(native_data),
                upstream_input_bytes=len(upstream_data), native_input_bytes=len(native_data),
                snapshot_sha256=digest(encode(files)), source_probe_sha256=digest(source.encode()))
    return info, rows, declarations, source, upstream_data, native_data, key


def normalized(rows, pairs, body_digest):
    result = dict(pairs)
    require(len(result) == len(pairs) and set(result) <= rows.keys())
    require(all(isinstance(value, str) and value for value in result.values()))
    require(isinstance(body_digest, str) and len(body_digest) == 64
            and all(c in "0123456789abcdef" for c in body_digest))
    return dict(declarations=sorted([name, row[2]] for name, row in rows.items()),
                changes=sorted([name, value] for name, value in result.items()),
                manifest_sha256=body_digest)


def reference_report(data, rows, declarations, key):
    reports = json.loads(data, object_pairs_hook=unique)
    require(isinstance(reports, list) and len(reports) == 1)
    report = reports[0]
    require(set(report) == {"inputs", key} and sorted(report["inputs"]) == sorted(declarations))
    edits = report[key]
    require(set(edits) == {"changes", "digest"})
    return normalized(rows, edits["changes"], edits["digest"])


def native_extract(data, rows):
    deps = json.loads(data, object_pairs_hook=unique)
    require(isinstance(deps, list) and len(deps) == len(rows))
    require(all(d["manager"] == d["datasource"] == "npm" and d["file"] == MANIFEST for d in deps))
    require({d["name"]: d["current"] for d in deps} == {name: row[2] for name, row in rows.items()})


def native_plan(data):
    plan = load(data)
    require(not plan["warnings"] and len(plan["groups"]) <= 1)
    if not plan["groups"]:
        return []
    group, = plan["groups"]
    job, = group["jobs"]
    require(group["name"] == "combined" and job["manager"] == "npm" and job["updates"])
    return [[row["dep"]["name"], row["next"]] for row in job["updates"]]


def child(command, cwd, env, data, sampled, *, upstream=False):
    # Input is already frozen. Output is size-bounded, and wait4 collects
    # the actual child usage without the caller's memory or summed peaks.
    with tempfile.TemporaryFile() as stdin, tempfile.TemporaryFile() as stderr:
        stdin.write(data)
        stdin.seek(0)
        start = time.perf_counter_ns()
        process = subprocess.Popen(command, cwd=cwd, env=env, stdin=stdin,
                                   stdout=subprocess.PIPE, stderr=stderr)
        observer = None
        output = bytearray()
        try:
            if sampled:
                observer = Observer(process.pid)
            try:
                pid, status, usage = wait_for_plan(process.pid, timeout=60,
                    capture=(process.stdout.fileno(), output, OUTPUT_LIMIT))
            except BaseException:
                # wait_for_plan has already killed and reaped on failure.
                process.returncode = 1
                raise
            process.returncode = os.waitstatus_to_exitcode(status)
            ended = time.perf_counter_ns()
            stderr.seek(0)
            require(pid == process.pid and process.returncode == 0)
            diagnostic = stderr.read(len(LOGGER_NOT_INITIALIZED) + 1)
            diagnostic_class = stderr_class(diagnostic, upstream)
        finally:
            try:
                if process.returncode is None:
                    process.kill()
                    _, status, _ = os.wait4(process.pid, 0)
                    process.returncode = os.waitstatus_to_exitcode(status)
                process.stdout.close()
            finally:
                samples = observer.close() if observer else []
        metrics = dict(wall_ns=ended-start, user_seconds=usage.ru_utime,
                       system_seconds=usage.ru_stime, peak_rss_kib=usage.ru_maxrss,
                       input_blocks=usage.ru_inblock, output_blocks=usage.ru_oublock,
                       output_bytes=len(output), stderr_bytes=len(diagnostic),
                       stderr_class=diagnostic_class, stderr_sha256=digest(diagnostic))
        if sampled:
            metrics["memory"] = dict(samples=samples, observed=observed_area(samples, (start, ended)))
        return bytes(output), metrics


def operator_task(side, case, files, native, node, root, sampled):
    _, rows, declarations, source, upstream_data, native_data, key = case
    children = []
    # Private empty cwd creation is fixed setup outside timed invocation.
    with tempfile.TemporaryDirectory() as cwd:
        start = time.perf_counter_ns()
        def run(command, directory, env, data):
            out, metrics = child(command, directory, env, data, sampled, upstream=(side == "renovate"))
            children.append(metrics)
            return out
        if side == "renovate":
            result = reference_report(run([str(node), "--permission", "--allow-fs-read=.", "--input-type=module", "-e", source],
                root, {"PATH": os.environ["PATH"], "LOG_LEVEL": "fatal", "RENOVATE_X_IGNORE_RE2": "true"}, upstream_data), rows, declarations, key)
        else:
            require(side == "renovo")
            native_extract(run([str(native), "extract"], cwd, {}, native_data), rows)
            changes = native_plan(run([str(native), "plan"], cwd, {}, native_data))
            body = files[MANIFEST]
            if changes:
                patch = load(run([str(native), "patch", "combined"], cwd, {}, native_data))
                require(set(patch) == {MANIFEST} and patch[MANIFEST] != body)
                body = patch[MANIFEST]
            result = normalized(rows, changes, digest(body.encode()))
        elapsed = time.perf_counter_ns() - start
    return result, dict(wall_ns=elapsed, child_count=len(children), children=children,
                        user_seconds=sum(row["user_seconds"] for row in children),
                        system_seconds=sum(row["system_seconds"] for row in children),
                        largest_child_peak_rss_kib=max(row["peak_rss_kib"] for row in children),
                        normalized_report_sha256=digest(encode(result)))


def summarize(rows, sampled):
    result = dict(cold=latency(rows), tasks=len(rows), child_count=sum(r["child_count"] for r in rows),
                  child_user_seconds=sum(r["user_seconds"] for r in rows),
                  child_system_seconds=sum(r["system_seconds"] for r in rows),
                  largest_child_peak_rss_kib=max(r["largest_child_peak_rss_kib"] for r in rows))
    if sampled:
        children = [c["memory"]["observed"] for row in rows for c in row["children"]]
        measured = [c for c in children if c["observed_intervals"]]
        result["memory"] = dict(sampled_children=len(children), observed_children=len(measured),
            samples=sum(c["samples"] for c in children), observed_intervals=sum(c["observed_intervals"] for c in measured),
            observed_seconds=sum(c["observed_seconds"] for c in measured), max_gap_ms=max(c["max_gap_ms"] for c in children))
        # Sequential children's observed residence costs sum only over their
        # own valid intervals; no interpolation of caller/launch gaps.
        if measured:
            for kind in ("rss", "pss"):
                result["memory"][f"{kind}_gib_seconds"] = sum(c[f"{kind}_gib_seconds"] for c in measured)
    return result


def benchmark(args, emit=ignore_event):
    started = time.perf_counter_ns()
    native, nsha, nstat = executable(args.binary)
    node, zsha, zstat = executable(args.node)
    require(nsha == args.native_sha256 and zsha == args.node_sha256)
    root = args.root.resolve(strict=True)
    verify(root)
    inventory = load(INVENTORY.read_bytes())
    require(len(inventory) == 4 and (args.project is None or args.project in inventory))
    cases = []
    for name, entry in sorted(inventory.items()):
        require(name.isascii() and name.replace("-", "").isalnum() and set(entry["files"]) == {MANIFEST, LOCK})
        if args.project is not None and args.project != name:
            continue
        files = read_files(args.corpus / name, entry["files"])
        for mode in ("auto", "bump"):
            for locked_only in (True, False):
                case = prepare_case(files, mode, locked_only)
                require(case[0]["declarations"] == entry["direct"])
                cases.append((name+":"+case[-1], case, files))
    setup_ns = time.perf_counter_ns() - started
    result = dict(schema=1, scope="equivalent_cold_npm_manifest_operator", revision=REVISION,
        native_sha256=nsha, node_sha256=zsha, setup_verification_ns=setup_ns,
        source_probe_sha256=digest(PROBE.encode()), cases={})
    if args.preflight_only:
        result.update(preflight_only=True, cases={name: case[0] for name, case, _ in cases})
        return result
    result.update(noop_child_peak_rss_kib=launch_control(), sample_interval_ms=SAMPLE_INTERVAL*1000,
                  max_sample_gap_ns=MAX_GAP_NS, clock_ticks_per_second=HZ)
    emit("verified_before", revision=REVISION, native_sha256=nsha, node_sha256=zsha, elapsed_ns=setup_ns)
    for index, (name, case, files) in enumerate(cases):
        phases = {}
        expected_digest = None
        for sampled, rounds in ((False, args.rounds), (True, args.sample_rounds)):
            phase = "sampled" if sampled else "unsampled"
            rows = {side: [] for side in ("renovate", "renovo")}
            for i in range(rounds):
                order = tuple(rows)[::(1 if (i+index)%2 == 0 else -1)]
                emit("pair_started", case=name, phase=phase, round=i+1, order=order)
                comparable = {}
                for side in order:
                    comparable[side], row = operator_task(side, case, files, native, node, root, sampled)
                    rows[side].append(row)
                require(comparable["renovate"] == comparable["renovo"])
                report_digest = rows["renovate"][-1]["normalized_report_sha256"]
                require(report_digest == rows["renovo"][-1]["normalized_report_sha256"])
                require(expected_digest is None or expected_digest == report_digest)
                expected_digest = report_digest
                emit("pair_completed", case=name, phase=phase, round=i+1, order=order,
                     rows={side: values[-1] for side, values in rows.items()})
            phases[phase] = dict(raw=rows, summary={side: summarize(values, sampled) for side, values in rows.items()})
        result["cases"][name] = dict(**case[0], normalized_report_sha256=expected_digest, **phases)
        emit("case_completed", case=name)
    verify(root)  # same pinned source, no timing claim
    verify_executable(native, nstat)
    verify_executable(node, zstat)
    emit("verified_after")
    emit("completed", cases=list(result["cases"]))
    return result


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("corpus", type=Path)
    p.add_argument("--root", type=Path, required=True)
    p.add_argument("--binary", type=Path, required=True)
    p.add_argument("--native-sha256", required=True)
    p.add_argument("--node", type=Path, required=True)
    p.add_argument("--node-sha256", required=True)
    p.add_argument("--project")
    p.add_argument("--rounds", type=int, choices=(2, 4, 6, 8), default=2)
    p.add_argument("--sample-rounds", type=int, choices=(2, 4), default=2)
    mode = p.add_mutually_exclusive_group()
    mode.add_argument("--checkpoint", type=Path)
    mode.add_argument("--preflight-only", action="store_true")
    args = p.parse_args()
    if sys.platform != "linux":
        p.error("Linux child accounting required")
    try:
        with (Checkpoint(args.checkpoint) if args.checkpoint else nullcontext()) as recorder:
            print(json.dumps(benchmark(args, recorder.record if recorder else ignore_event), sort_keys=True, indent=2))
    except (KeyError, TypeError, ValueError, OSError, subprocess.SubprocessError) as error:
        p.exit(1, f"Public npm cold operator comparison failed ({type(error).__name__})\n")


if __name__ == "__main__":
    main()
