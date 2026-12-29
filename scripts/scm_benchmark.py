#!/usr/bin/env python3
"""Compare offline SCM readers on identical synthetic GitHub PR pages on Linux."""
import argparse
import hashlib
import json
import os
import statistics
import tempfile
import time

from benchmark import wait_for_plan


def write_input(stream, page_size):
    updates = [{"dep": {"manager": "npm", "datasource": "npm", "name": "widget",
                        "file": "package.json", "current": "1.0.0"}, "next": "1.1.0"}]
    group = {"name": "weekly", "updates": updates}
    ledger = [{"number": 1, "group": group, "head": "a" * 40, "branch": "renovo/test"}]
    body = "x" * 10240
    rows = [{"number": n, "state": "open", "body": body,
             "base": {"repo": {"id": 7}, "ref": "main"},
             "head": {"repo": {"id": 7}, "sha": "a" * 40,
                      "ref": "renovo/test" if n == 1 else f"feature/{n}"},
             "user": {"id": 4}} for n in range(1, 1001)]
    pages = [rows[i:i + page_size] for i in range(0, len(rows), page_size)]
    payload = {"platform": "github", "repository_id": 7, "bot_id": 4, "base": "main",
               "desired": [group], "records": ledger, "pages": pages, "complete": True}
    for chunk in json.JSONEncoder(separators=(",", ":")).iterencode(payload):
        stream.write(chunk.encode())
    stream.flush()


def run(binary, stream):
    with tempfile.TemporaryFile() as output, open(os.devnull, "wb") as sink:
        stream.seek(0)
        redirects = [(os.POSIX_SPAWN_DUP2, file.fileno(), fd)
                     for fd, file in enumerate((stream, output, sink))]
        start = time.perf_counter_ns()
        pid = os.posix_spawnp(binary, [binary, "scm"], {}, file_actions=redirects)
        _, code, usage = wait_for_plan(pid)
        elapsed = time.perf_counter_ns() - start
        if code:
            raise ValueError("SCM reader failed")
        output.seek(0)
        data = output.read()
        if json.loads(data) != [{"action": "unchanged", "group": "weekly", "number": 1,
                                 "expected_head": "a" * 40}]:
            raise ValueError("unexpected SCM decision")
        return hashlib.sha256(data).hexdigest(), usage.ru_maxrss, elapsed, usage.ru_utime + usage.ru_stime


def compare(binaries, size, runs):
    with tempfile.TemporaryFile() as stream:
        write_input(stream, size)
        samples = [[] for _ in binaries]
        digest = None
        for lap in range(runs + 1):
            for i in range(len(binaries)):
                index = (i + lap) % len(binaries)
                observed, rss, elapsed, cpu = run(binaries[index], stream)
                if digest and digest != observed:
                    raise ValueError("inconsistent SCM output")
                digest = observed
                if lap:
                    samples[index].append((rss, elapsed, cpu))
    return {"page_size": size, "runs": runs, "output_sha256": digest,
            "results": [{"median_rss_kib": statistics.median(r for r, _, _ in rows),
                         "peak_rss_kib": max(r for r, _, _ in rows),
                         "median_wall_ns": statistics.median(t for _, t, _ in rows),
                         "median_cpu_seconds": statistics.median(c for _, _, c in rows)}
                        for rows in samples]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binaries", nargs="+")
    parser.add_argument("--runs", type=int, default=7)
    options = parser.parse_args()
    if options.runs < 1:
        parser.error("positive run count required")
    print(json.dumps([compare(options.binaries, n, options.runs) for n in [50, 1000]], indent=2))
