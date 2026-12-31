"""Sample Linux proportional set size while four audited planners overlap."""
from contextlib import ExitStack
import argparse
import hashlib
import json
import os
from pathlib import Path
import selectors
import subprocess
import tempfile
import time

from benchmark import DigestCapture
from compare import load
from workspace_scale import check_ownership, ownership
from scale_gate import fixture, dense_fixture, verify, verify_dense, run_plan, OUTPUT_LIMIT


OBSERVATION_SECONDS = 60


def rollup(text):
    values = {}
    for line in text.splitlines():
        key, _, tail = line.partition(":")
        if key in ("Rss", "Pss"):
            fields = tail.split()
            if key in values or len(fields) != 2 or fields[1] != "kB" or not fields[0].isascii() or not fields[0].isdigit():
                raise ValueError("invalid rollup")
            values[key] = int(fields[0])
    if not 0 < values.get("Pss", 0) <= values.get("Rss", 0):
        raise ValueError("missing or inconsistent rollup")
    return values["Rss"], values["Pss"]


def stop(child):
    if child.poll() is None:
        child.kill()
    child.wait()


MANAGERS = (
    ("npm", "npm", "package.json", '{"dependencies":{"widget":"1.0.0"}}', "1.1.0"),
    ("bundler", "rubygems", "Gemfile", "gem 'widget', '1.0.0'\n", "1.2.0"),
    ("cargo", "crate", "Cargo.toml", '[dependencies]\nwidget = "1.0.0"\n', "1.3.0"),
    ("dockerfile", "docker", "Dockerfile", "FROM widget:1.0.0\n", "1.4.0"),
)


def mixed_case(count, colocated):
    if count <= 0 or count % len(MANAGERS):
        raise ValueError("incomplete workspace")
    files = {}
    expected = {}
    releases = {}
    for i in range(count // len(MANAGERS)):
        for manager, source, filename, content, target in MANAGERS:
            directory = f"jobs/{i}" if colocated else f"jobs/{i}/{manager}"
            path = f"{directory}/{filename}"
            files[path] = content
            releases[source + ":widget"] = [target]
            expected[(manager, directory)] = dict(
                dep=dict(current="1.0.0", name="widget", manager=manager, datasource=source, file=path),
                next=target,
            )
    data = json.dumps(dict(files=files, config="{groupName:'shared'}", releases=releases),
                      separators=(",", ":")).encode()

    def audit(raw, size):
        report = load(raw)
        group, = report["groups"]
        if (report["schema"] != 1 or report["warnings"] or report["dependencies"] != size
                or group["name"] != "shared" or group["checked_files"] != sorted(files)
                or len(group["jobs"]) != size):
            raise ValueError("invalid mixed group")
        remaining = expected.copy()
        for job in group["jobs"]:
            update, = job["updates"]
            key = (job["manager"], job["workspace"])
            if key not in remaining or remaining.pop(key) != update:
                raise ValueError("incorrect manager or workspace assignment")
        if remaining:
            raise ValueError("missing manager")

    return data, audit


def measure(binary, count, *, mixed=False):
    binary = Path(binary).resolve(strict=True)
    cases = []
    for colocated, make, audit in ((True, fixture, verify), (False, dense_fixture, verify_dense)):
        if mixed:
            data, audit = mixed_case(count, colocated)
        else:
            data = make(count)
        cases.append(audited(binary, data, audit, count))
    return dict(updates_per_plan=count, **observe(binary, cases * 2))


def audited(binary, data, audit, *args):
    if not 0 < len(data) <= 16 << 20:
        raise ValueError("invalid snapshot size")
    with tempfile.TemporaryFile() as source:
        source.write(data)
        source.flush()
        _, report = run_plan(str(binary), source, output_limit=OUTPUT_LIMIT)
    audit(report, *args)
    return data, hashlib.sha256(report).digest()


def measure_workspaces(binary):
    binary = Path(binary).resolve(strict=True)
    cases = []
    declarations = {}
    for profile in ("mixed-internal", "wide", "unnamed", "dense"):
        data, count, total = ownership(profile)
        cases.append(audited(binary, data, check_ownership, profile, count, total))
        declarations[profile] = total
    return dict(workload="workspace", declarations=declarations, **observe(binary, cases))


class NoOverlappingSample(ValueError):
    """All four reports matched, but no complete overlap sweep was observed."""


def drain_until(selector, deadline, limit):
    while selector.get_map():
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            return
        for key, _ in selector.select(remaining):
            capture = key.data
            chunk = os.read(key.fd, min(65536, limit + 1 - len(capture)))
            if not chunk:
                selector.unregister(key.fileobj)
            elif len(capture) + len(chunk) > limit:
                raise ValueError("concurrent planner output exceeds limit")
            else:
                capture.extend(chunk)


def observe(binary, cases, *, output_limit=OUTPUT_LIMIT):
    return _observe(binary, cases, output_limit, include_tail=False)


def observe_tail(binary, cases, *, output_limit=OUTPUT_LIMIT):
    """Sample aggregates by live child count, including after a child exits.

    Each sweep reads procfs sequentially. Missing widths and time between
    sweeps have no memory estimate, and exited children are not included.
    This measures planner children only, without adding a resource gate.
    """
    return _observe(binary, cases, output_limit, include_tail=True)


def _observe(binary, cases, output_limit, *, include_tail):
    if len(cases) != 4:
        raise ValueError("expected four audited plans")
    if type(output_limit) is not int or output_limit <= 0:
        raise ValueError("invalid planner output limit")
    with ExitStack() as stack:
        tasks = []
        for data, digest in cases:
            source = stack.enter_context(tempfile.TemporaryFile())
            source.write(data)
            source.seek(0)
            tasks.append((source, digest))
        selector = stack.enter_context(selectors.DefaultSelector())
        children = []
        captures = []
        deadline = time.monotonic() + OBSERVATION_SECONDS
        for source, _ in tasks:
            child = subprocess.Popen([binary, "plan"], stdin=source, stdout=subprocess.PIPE,
                                     stderr=subprocess.DEVNULL, env={})
            stack.callback(stop, child)
            stack.callback(child.stdout.close)
            os.set_blocking(child.stdout.fileno(), False)
            capture = DigestCapture()
            selector.register(child.stdout, selectors.EVENT_READ, capture)
            children.append(child)
            captures.append(capture)
        widths = {}
        # Do not reap during a sweep. Discard any sweep spanning a child exit.
        while time.monotonic() < deadline:
            if include_tail:
                active = [child for child in children if child.poll() is None]
            else:
                active = children if all(child.poll() is None for child in children) else []
            if not active:
                break
            rows = []
            try:
                for child in active:
                    proc = Path("/proc") / str(child.pid)
                    if not (proc / "exe").samefile(binary):
                        raise ValueError("unexpected process image")
                    rows.append(rollup((proc / "smaps_rollup").read_text()))
            except (FileNotFoundError, ProcessLookupError) as error:
                # Procfs can lose an exiting child's entries before poll
                # observes the exit. Check every exit status and report below.
                reading_proc = error.filename in (str(proc / "exe"), str(proc / "smaps_rollup"))
                if not reading_proc and not (isinstance(error, ProcessLookupError) and error.filename is None):
                    raise
                if not include_tail:
                    break
                # Allow time for waitpid to observe this exit before the
                # next sweep. An unavailable entry for a still-live child
                # is an observation failure rather than a missing width.
                sweep_end = min(deadline, time.monotonic() + 0.002)
                drain_until(selector, sweep_end, output_limit)
                time.sleep(max(0, sweep_end - time.monotonic()))
                if child.poll() is None:
                    raise
                continue
            except (OSError, ValueError):
                if include_tail:
                    exited = child.poll() is not None
                else:
                    exited = any(c.poll() is not None for c in children)
                if not exited:
                    raise
                rows.clear()
            if len(rows) == len(active) and not any(c.poll() is not None for c in active):
                width = len(active)
                samples, peak_rss, peak_pss = widths.get(width, (0, 0, 0))
                widths[width] = (samples + 1, max(peak_rss, sum(row[0] for row in rows)),
                                 max(peak_pss, sum(row[1] for row in rows)))
            elif not include_tail:
                break
            sweep_end = min(deadline, time.monotonic() + 0.002)
            drain_until(selector, sweep_end, output_limit)
            time.sleep(max(0, sweep_end - time.monotonic()))
        drain_until(selector, deadline, output_limit)
        if selector.get_map():
            raise ValueError("concurrent planner output deadline exceeded")
        for child, capture, (_, digest) in zip(children, captures, tasks, strict=True):
            if child.wait(timeout=max(0, deadline - time.monotonic())):
                raise ValueError("planner failed")
            if capture.digest.digest() != digest:
                raise ValueError("concurrent report drift")
        if not widths:
            raise NoOverlappingSample("no complete overlapping sample")
        if include_tail:
            return {"by_active_count": {
                str(width): dict(complete_sweeps=samples, sampled_peak_sum_rss_kib=peak_rss,
                                 sampled_peak_sum_pss_kib=peak_pss)
                for width, (samples, peak_rss, peak_pss) in sorted(widths.items())
            }}
        samples, peak_rss, peak_pss = widths[4]
        return dict(simultaneous_plans=4, complete_sweeps=samples,
                    sampled_peak_sum_pss_kib=peak_pss, sampled_peak_sum_rss_kib=peak_rss)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="target/release/renovo")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--mixed", action="store_true", help="compare colocated and separated manager inputs")
    mode.add_argument("--workspace", action="store_true", help="sample four distinct workspace ownership profiles")
    args = parser.parse_args()
    try:
        result = measure_workspaces(args.binary) if args.workspace else measure(args.binary, 4096, mixed=args.mixed)
        if args.mixed:
            result["workload"] = "mixed"
        print(json.dumps(result))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        parser.exit(2, "Concurrent memory observation unavailable or invalid\n")
