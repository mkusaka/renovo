"""Profile bounded nested npm v3 previews on Linux, with no registry requests."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import select
import signal
import statistics
import subprocess
import sys
import tempfile
import time

from benchmark import wait_for_plan
from compare import load, require


def snapshot(nodes, levels):
    require(20 <= nodes <= 16384 and 2 <= levels <= 17)
    integrity = "sha512-" + base64.b64encode(bytes([42]) * 64).decode()
    root = dict(name="demo", version="1.0.0", devDependencies={"alpha": "^1.0.0"})
    records = {"": root}

    def package(path, name):
        filename = name.split("/")[-1]
        records[path] = dict(version="1.0.1", dev=True, integrity=integrity,
                             resolved=f"https://registry.npmjs.org/{name}/-/{filename}-1.0.1.tgz")
        return records[path]

    first = package("node_modules/alpha", "alpha")
    first["dependencies"] = {"host": "^1.0.0"}
    first["peerDependencies"] = {"runtime": "^1.0.0"}
    for name in ("host", "runtime"):
        package("node_modules/" + name, name)
    missing = nested = 0
    for index in range(nodes - 3):
        branch, level = divmod(index, levels)
        name = f"@example/plugin-{branch}" if level == 0 else f"layer-{level}"
        if level == 0:
            parent, prefix = first, ""
        else:
            nested += 1
        parent["dependencies"][name] = "^1.0.0"
        prefix += "node_modules/" + name
        parent = package(prefix, name)
        parent["dependencies"] = {"host": "^1.0.0"}
        parent["peerDependencies"] = {"runtime": "^1.0.0"}
        if index % 4 == 0:
            parent["optionalDependencies"] = {"absent": "~2.0.0"}
            missing += 1
        prefix += "/"
    lock = dict(name="demo", version="1.0.0", lockfileVersion=3, requires=True, packages=records)
    inputs = dict(schema=1, manifest=json.dumps(root), lock=json.dumps(lock))
    require(len(inputs["lock"]) <= 8 * 1024 * 1024)
    expected = dict(schema=1, direct=1, records=nodes, edges=2 + 3 * (nodes - 3),
                    peer_edges=nodes - 2, nested=nested, absent_optional=missing)
    return inputs, expected


def checked_input(nodes, levels):
    inputs, expected = snapshot(nodes, levels)
    data = json.dumps(inputs).encode()
    require(len(data) <= 16 * 1024 * 1024)
    return data, expected


def validate(binary, data, expected):
    audited = subprocess.run([binary, "verify-npm-graph"], env={}, input=data,
                             capture_output=True, timeout=60, check=True)
    require(load(audited.stdout) == expected and not audited.stderr)
    invalid, _ = checked_input(20, 17)
    held = subprocess.run([binary, "preview-npm-dev-pins"], env={}, input=invalid,
                          capture_output=True, timeout=60)
    require(held.returncode == 1 and not held.stdout)


def sample(binary, stream):
    with tempfile.TemporaryFile() as output, tempfile.TemporaryFile() as errors:
        stream.seek(0)
        actions = [(os.POSIX_SPAWN_DUP2, f.fileno(), n) for n, f in enumerate((stream, output, errors))]
        start = time.monotonic()
        pid = os.posix_spawn(binary, [binary, "preview-npm-dev-pins"], {}, file_actions=actions)
        peak = samples = 0
        # Read only this child. The named mapping measures brk arena growth,
        # not live allocations, mmap-backed buffers or all allocator arenas.
        try:
            fd = os.pidfd_open(pid)
            try:
                while not select.select([fd], [], [], 0.01)[0]:
                    require(time.monotonic() - start < 60)
                    with Path(f"/proc/{pid}/maps").open("rb") as maps:
                        for line in maps:
                            if line.rstrip().endswith(b"[heap]"):
                                low, high = line.split()[0].split(b"-")
                                peak = max(peak, (int(high, 16) - int(low, 16)) // 1024)
                                samples += 1
                                break
            finally:
                os.close(fd)
        except BaseException:
            try:
                os.kill(pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            os.waitpid(pid, 0)
            raise
        _, status, stats = wait_for_plan(pid)
        require(not status and not errors.tell())
        output.seek(0)
        digest = hashlib.file_digest(output, "sha256").hexdigest()
        return dict(cpu_ms=round((stats.ru_utime + stats.ru_stime) * 1000, 3),
                    heap_kib=peak, samples=samples, rss_kib=stats.ru_maxrss), digest


def run(binary, baseline, nodes, levels, repeats):
    data, expected = checked_input(nodes, levels)
    sides = [("candidate", binary)]
    if baseline:
        sides.insert(0, ("baseline", baseline))
    for _, path in sides:
        validate(path, data, expected)
    measurements = {label: [] for label, _ in sides}
    digest = None
    with tempfile.TemporaryFile() as stream:
        stream.write(data)
        stream.flush()
        for index in range(1 + repeats):
            for label, path in sides:
                sample_data, observed = sample(path, stream)
                require(digest is None or observed == digest)
                digest = observed
                if index:
                    measurements[label].append(sample_data)
            sides.reverse()
    result = dict(levels=levels, metrics=expected, bytes=len(data), sha256=digest)
    for label, rows in measurements.items():
        result[label] = dict(peak_rss_kib=max(row["rss_kib"] for row in rows),
                             peak_heap_kib=max(row["heap_kib"] for row in rows) or None,
                             median_cpu_ms=statistics.median(row["cpu_ms"] for row in rows),
                             samples=sum(row["samples"] for row in rows))
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True)
    parser.add_argument("--baseline")
    parser.add_argument("--nodes", type=int, default=4096)
    parser.add_argument("--levels", type=int, choices=range(2, 17), default=16)
    parser.add_argument("--runs", type=int, default=3)
    args = parser.parse_args()
    if sys.platform != "linux" or not 1 <= args.runs <= 25:
        parser.error("Linux and 1 to 25 repeated runs are required")
    try:
        print(json.dumps(run(args.binary, args.baseline, args.nodes, args.levels, args.runs)))
    except (ValueError, OSError, subprocess.SubprocessError):
        sys.exit("nested npm benchmark failed")
