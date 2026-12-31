#!/usr/bin/env python3
"""Paired cost of pinned upstream/native persistent synthetic grouping workers.

This is the existing offline reviewed grouping scope and output oracle, not
an end-to-end Renovate registry/SCM job. Unsampled timing and independently
sampled memory-area rounds are deliberately separate.
"""
import argparse
from contextlib import nullcontext
import hashlib
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import sys
import threading
import time

from compare import REVISION, load, normalize, require
from group_benchmark import expanded, node_worker, receive
from groups_oracle import FIXTURE, verify
from parallel_memory import rollup
from public_performance import executable, launch_control, verify_executable

MAX_GAP_NS = 50_000_000
SAMPLE_INTERVAL = .002
HZ = os.sysconf("SC_CLK_TCK")


def proc_stat(pid):
    # comm field can contain spaces and parentheses; split after its last ).
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    user, system, start = int(fields[11]), int(fields[12]), int(fields[19])
    require(user >= 0 and system >= 0 and start >= 0 and HZ > 0)
    return (user,system),start


def proc_ticks(pid):
    return proc_stat(pid)[0]


def cpu_delta(start, end):
    user, system = ((b-a)/HZ for a,b in zip(start, end, strict=True))
    require(user >= 0 and system >= 0)
    return dict(user_seconds=user, system_seconds=system, total_seconds=user+system)


def observed_area(samples, window=None):
    area_rss = area_pss = observed = intervals = max_gap = 0
    samples_in_window = [row for row in samples if window is None or window[0] <= row[0] <= window[1]]
    for (ta,ra,pa),(tb,rb,pb) in zip(samples, samples[1:]):
        elapsed = tb-ta
        require(elapsed > 0 and 0 < pa <= ra and 0 < pb <= rb)
        if window is not None and (ta < window[0] or tb > window[1]):
            continue
        max_gap = max(max_gap, elapsed)
        if elapsed > MAX_GAP_NS:
            continue
        observed += elapsed
        intervals += 1
        area_rss += (ra+rb)*elapsed/2
        area_pss += (pa+pb)*elapsed/2
    result = dict(samples=len(samples_in_window), observed_intervals=intervals,
                  observed_seconds=observed/1e9, max_gap_ms=max_gap/1e6)
    if observed:
        result.update(rss_gib_seconds=area_rss/(1<<20)/1e9,
                      pss_gib_seconds=area_pss/(1<<20)/1e9,
                      mean_rss_kib=area_rss/observed, mean_pss_kib=area_pss/observed,
                      peak_sample_rss_kib=max(row[1] for row in samples_in_window),
                      peak_sample_pss_kib=max(row[2] for row in samples_in_window))
    # No valid sampled interval is unobserved, not a zero cost.
    return result


class Observer:
    def __init__(self, pid):
        self.pid = pid
        self.identity = proc_stat(pid)[1]
        self.samples = []
        self.error = None
        self.stop = threading.Event()
        self.thread = threading.Thread(target=self.run)
        self.thread.start()

    def run(self):
        path = Path(f"/proc/{self.pid}/smaps_rollup")
        while not self.stop.is_set():
            try:
                before = time.perf_counter_ns()
                if proc_stat(self.pid)[1] != self.identity:
                    break
                rss, pss = rollup(path.read_text())
                after = time.perf_counter_ns()
                # A reaped PID must never turn into another process's sample.
                if proc_stat(self.pid)[1] != self.identity:
                    break
                self.samples.append(((before+after)//2,rss,pss))
            except (FileNotFoundError, ProcessLookupError):
                break
            except OSError as error:
                self.error = type(error).__name__
                break
            except ValueError:
                # A process in its exec/exit transition can momentarily have
                # no resident mapping. That interval must not be invented.
                pass
            self.stop.wait(SAMPLE_INTERVAL)

    def close(self):
        self.stop.set()
        self.thread.join(2)
        require(not self.thread.is_alive() and self.error is None)
        return self.samples


def reap(worker, timeout=30):
    deadline = time.monotonic()+timeout
    while True:
        pid, status, usage = os.wait4(worker.pid, os.WNOHANG)
        if pid:
            require(pid == worker.pid)
            worker.returncode = os.waitstatus_to_exitcode(status)
            return usage
        if time.monotonic() >= deadline:
            raise TimeoutError("grouping worker did not stop")
        time.sleep(.01)


def measure(command, cwd, expected, runs, *, dense_input=None, sampled=False):
    env = {"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"}
    if dense_input is not None:
        env["RENOVO_BENCH_DENSE"] = dense_input.decode()
    start = time.perf_counter_ns()
    worker = subprocess.Popen(command,cwd=cwd,env=env,stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE,stderr=subprocess.DEVNULL)
    observer = None
    observations = []
    try:
        if sampled:
            observer = Observer(worker.pid)
        line, startup = receive(worker,start)
        require(line == b"ready")
        ready = time.perf_counter_ns()
        ready_ticks = proc_ticks(worker.pid)
        rows = []
        after_first = ready
        first_ticks = ready_ticks
        for i in range(runs+1):
            begin = time.perf_counter_ns()
            worker.stdin.write(b"+")
            worker.stdin.flush()
            line,row = receive(worker,begin)
            result = load(line)
            require(normalize({**result,"schema":1},reference=True) == expected)
            row["report_bytes"] = len(line)
            rows.append(row)
            if i == 0:
                after_first = time.perf_counter_ns()
                first_ticks = proc_ticks(worker.pid)
        after_warm = time.perf_counter_ns()
        warm_ticks = proc_ticks(worker.pid)
        worker.stdin.close()
        usage = reap(worker)
        ended = time.perf_counter_ns()
        require(worker.returncode == 0 and len(rows)==runs+1)
        result = dict(startup=startup, first=rows[0], warm=rows[1:],
                      worker_span_seconds=(ended-start)/1e9, user_seconds=usage.ru_utime,
                      system_seconds=usage.ru_stime, wait4_peak_rss_kib=usage.ru_maxrss,
                      input_blocks=usage.ru_inblock, output_blocks=usage.ru_oublock,
                      startup_cpu_ticks_since_exec=ready_ticks,
                      first_cpu=cpu_delta(ready_ticks,first_ticks),
                      warm_cpu=cpu_delta(first_ticks,warm_ticks))
    finally:
        # Always reap and close both pipes even when the observing thread or
        # an actual reference response fails. Never leave a live worker.
        try:
            if worker.returncode is None:
                worker.kill()
                _,status,_ = os.wait4(worker.pid,0)
                worker.returncode = os.waitstatus_to_exitcode(status)
            if not worker.stdin.closed:
                worker.stdin.close()
            worker.stdout.close()
        finally:
            if observer:
                observations = observer.close()
    if sampled:
        result["memory"] = dict(samples=observations,
                                all_observed=observed_area(observations),
                                startup=observed_area(observations,(start,ready)),
                                first=observed_area(observations,(ready,after_first)),
                                warm=observed_area(observations,(after_first,after_warm)))
    return result


def latency(rows):
    values = sorted(row["wall_ns"]/1e6 for row in rows)
    require(bool(values) and min(values)>0)
    return dict(samples=len(values), p50_ms=statistics.median(values),
                p95_ms=values[math.ceil(.95*len(values))-1],
                throughput_per_second=len(values)*1000/sum(values))


def live_peak(row):
    return max(x["peak_rss_kib"] for x in [row["startup"],row["first"],*row["warm"]])


def aggregate(rows):
    warm = [item for row in rows for item in row["warm"]]
    cold = [dict(wall_ns=row["startup"]["wall_ns"]+row["first"]["wall_ns"]) for row in rows]
    return dict(startup=latency([row["startup"] for row in rows]),
                first=latency([row["first"] for row in rows]),
                cold_ready_plus_first=latency(cold),warm=latency(warm),
                live_peak_rss_kib=max(map(live_peak,rows)),
                wait4_peak_rss_kib=max(row["wait4_peak_rss_kib"] for row in rows),
                worker_total_user_seconds=sum(row["user_seconds"] for row in rows),
                worker_total_system_seconds=sum(row["system_seconds"] for row in rows),
                warm_cpu_user_seconds=sum(row["warm_cpu"]["user_seconds"] for row in rows),
                warm_cpu_system_seconds=sum(row["warm_cpu"]["system_seconds"] for row in rows),
                input_blocks=sum(row["input_blocks"] for row in rows),
                output_blocks=sum(row["output_blocks"] for row in rows),
                warm_report_bytes=sum(item["report_bytes"] for item in warm))


def aggregate_area(rows):
    result = {}
    for phase in ("all_observed","startup","first","warm"):
        items = [row["memory"][phase] for row in rows]
        valid = [item for item in items if item["observed_intervals"]]
        seconds = sum(item["observed_seconds"] for item in valid)
        summary = dict(sampled_workers=len(items), workers_with_valid_intervals=len(valid),
                       observed_intervals=sum(item["observed_intervals"] for item in valid),
                       observed_seconds=seconds, samples=sum(item["samples"] for item in items),
                       max_gap_ms=max(item["max_gap_ms"] for item in items))
        if seconds:
            for kind in ("rss","pss"):
                total=sum(item[f"{kind}_gib_seconds"] for item in valid)
                summary[f"{kind}_gib_seconds"]=total
                summary[f"mean_{kind}_kib"]=total*(1<<20)/seconds
                summary[f"peak_sample_{kind}_kib"]=max(item[f"peak_sample_{kind}_kib"] for item in valid)
        result[phase]=summary
    return result


def fixture(dense):
    data = FIXTURE.read_bytes()
    reference = load((FIXTURE.parent/"groups.reference.json").read_bytes())
    require(reference["revision"]==REVISION and reference["snapshot_sha256"]==hashlib.sha256(data).hexdigest())
    if dense:
        data,reference = expanded(data,reference)
    expected=normalize(reference,reference=True)
    return data,expected


def expected_digest(expected):
    groups, warnings = expected
    # Normalized reports are Counters whose grouping keys are tuples; keep
    # counts and ordering rather than serializing tuple-keyed maps or losing
    # duplicate groups.
    report = {"groups": [[name, list(rows), count] for (name,rows),count in sorted(groups.items())],
              "warnings": sorted(warnings.items())}
    return hashlib.sha256(json.dumps(report,sort_keys=True,separators=(",",":")).encode()).hexdigest()


class Checkpoint:
    """Exclusive append-only local record; no partial round is a pass."""
    def __init__(self, path):
        self.file = path.open("x", encoding="utf-8")

    def __enter__(self):
        return self

    def __exit__(self, *_):
        self.file.close()

    def record(self, event, **fields):
        # Keep a complete JSON line for each completed transition. Pair rows
        # are appended only after both full worker lifetimes and all equality
        # and memory gates passed, never while a worker is being timed.
        self.file.write(json.dumps(dict(event=event, **fields), sort_keys=True) + "\n")
        self.file.flush()
        print(f"group-cost {event} {fields.get('case', '')} {fields.get('phase', '')} {fields.get('round', '')}",
              file=sys.stderr, flush=True)


def ignore_event(*_, **__):
    pass


def prepare(args):
    began = time.perf_counter_ns()
    native, sha, stat = executable(args.binary)
    node, nsha, nstat = executable(args.node)
    require(sha == args.native_sha256 and nsha == args.node_sha256)
    root = args.root.resolve(strict=True)
    verify(root)
    return native, sha, stat, node, nsha, nstat, root, time.perf_counter_ns() - began


def selected_fixtures(args):
    return (False, True) if args.fixture == "both" else (args.fixture == "dense",)


def case_details(data, expected, worker):
    return dict(snapshot_bytes=len(data), snapshot_sha256=hashlib.sha256(data).hexdigest(),
                normalized_expected_sha256=expected_digest(expected),
                reference_worker_sha256=hashlib.sha256(worker.encode()).hexdigest())


def preflight(args):
    # Optional independent setup check outside the quiet measurement slot.
    # This is not a caching exception: the actual run still verifies exact
    # source/executables before and after all measurements.
    native, sha, stat, node, nsha, nstat, root, elapsed = prepare(args)
    cases = {}
    for dense in selected_fixtures(args):
        data, expected = fixture(dense)
        cases["dense" if dense else "small"] = case_details(data, expected, node_worker(data))
    verify_executable(native, stat)
    verify_executable(node, nstat)
    return dict(schema=1, preflight_only=True, revision=REVISION,
                native_sha256=sha, node_sha256=nsha,
                prepare_verification_ns=elapsed, cases=cases)


def benchmark(args, emit=ignore_event):
    emit("started", revision=REVISION, fixture=args.fixture,
         native_sha256=args.native_sha256, node_sha256=args.node_sha256)
    native, sha, stat, node, nsha, nstat, root, before_ns = prepare(args)
    emit("verified_before", elapsed_ns=before_ns)
    noop = launch_control()
    output = {}
    for case_index, dense in enumerate(selected_fixtures(args)):
        name = "dense" if dense else "small"
        data, expected = fixture(dense)
        worker = node_worker(data)
        details = case_details(data, expected, worker)
        emit("case_started", case=name, **details)
        commands = {"renovate": ([str(node), "--permission", "--allow-fs-read=.", "--input-type=module", "-e", worker], root, None),
                    "renovo": ([str(native)], None, data if dense else None)}
        phases = {}
        for sampled, rounds, runs in ((False, args.rounds, args.dense_runs if dense else args.small_runs),
                                      (True, args.sample_rounds, args.sample_dense_runs if dense else args.sample_small_runs)):
            phase_name = "sampled" if sampled else "unsampled"
            rows = {side: [] for side in commands}
            for i in range(rounds):
                order = tuple(commands)[::(1 if (i + case_index) % 2 == 0 else -1)]
                emit("pair_started", case=name, phase=phase_name, round=i+1, runs=runs, order=order)
                pair_started = time.perf_counter_ns()
                latest = {}
                for side in order:
                    cmd, cwd, dense_data = commands[side]
                    row = measure(cmd, cwd, expected, runs, dense_input=dense_data, sampled=sampled)
                    rows[side].append(row)
                    latest[side] = live_peak(row)
                # Retain the original group worker memory limits for every
                # complete pair. A failed or half pair is never emitted.
                require(latest["renovo"] <= 65536 and 100*latest["renovo"] <= 25*latest["renovate"])
                emit("pair_completed", case=name, phase=phase_name, round=i+1, runs=runs,
                     order=order, elapsed_ns=time.perf_counter_ns()-pair_started,
                     rows={side: values[-1] for side, values in rows.items()})
            phase = dict(runs=runs, rounds=rounds, raw=rows,
                         summary={side: aggregate(values) for side, values in rows.items()})
            if sampled:
                phase["sampled_memory"] = {side: aggregate_area(values) for side, values in rows.items()}
            phases[phase_name] = phase
        output[name] = dict(**details, **phases)
        emit("case_completed", case=name)
    after_started = time.perf_counter_ns()
    verify_executable(native, stat)
    verify_executable(node, nstat)
    verify(root)
    after_ns = time.perf_counter_ns()-after_started
    emit("verified_after", elapsed_ns=after_ns)
    result = dict(schema=1, revision=REVISION, native_sha256=sha, node_sha256=nsha,
                  clock_ticks_per_second=HZ, noop_child_peak_rss_kib=noop,
                  max_sample_gap_ns=MAX_GAP_NS, sample_interval_ms=SAMPLE_INTERVAL*1000,
                  preparation_verification_ns=before_ns, final_verification_ns=after_ns,
                  cases=output)
    emit("completed", cases=list(output))
    return result

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("root",type=Path)
    p.add_argument("--binary",type=Path,required=True)
    p.add_argument("--native-sha256",required=True)
    p.add_argument("--node",type=Path,required=True)
    p.add_argument("--node-sha256",required=True)
    p.add_argument("--fixture",choices=("small","dense","both"),default="both")
    p.add_argument("--rounds",type=int,default=4)
    p.add_argument("--sample-rounds",type=int,default=2)
    p.add_argument("--small-runs",type=int,default=20)
    p.add_argument("--dense-runs",type=int,default=4)
    p.add_argument("--sample-small-runs",type=int,default=80)
    p.add_argument("--sample-dense-runs",type=int,default=16)
    mode=p.add_mutually_exclusive_group()
    mode.add_argument("--checkpoint",type=Path,help="exclusive JSONL local checkpoint of completed pairs; not a final report")
    mode.add_argument("--preflight-only",action="store_true",help="verify fixed source/executables and fixture before quiet slot; no worker")
    args=p.parse_args()
    if sys.platform != "linux" or not 2<=args.rounds<=8 or args.rounds%2 or not 2<=args.sample_rounds<=4 or args.sample_rounds%2 or not all(1<=v<=400 for v in (args.small_runs,args.dense_runs,args.sample_small_runs,args.sample_dense_runs)):
        p.error("Linux, balanced even rounds and bounded request counts required")
    try:
        with (Checkpoint(args.checkpoint) if args.checkpoint else nullcontext()) as checkpoint:
            report=preflight(args) if args.preflight_only else benchmark(args, checkpoint.record if checkpoint else ignore_event)
            print(json.dumps(report,sort_keys=True,indent=2))
    except (KeyError,TypeError,ValueError,OSError,subprocess.SubprocessError) as exc:
        p.exit(1,f"Paired group cost comparison failed ({type(exc).__name__})\n")

if __name__ == "__main__":
    main()
