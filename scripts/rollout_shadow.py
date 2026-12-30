"""Bind a read-only deployment check to an independently reviewed corpus."""
import argparse
import hashlib
import json
import os
import stat
from pathlib import Path
import subprocess

from compare import load, require
from shadow import audit


LIMIT = 16 << 20
HASH_CHUNK = 64 << 10
MAX_ENTRIES = 4096

# Ordered commitment to the four reviewed npm histories, both range
# strategies, both catalog choices and the two planner budgets.
PUBLIC_SHADOW_LIMITS = (65536, 2000)
PUBLIC_SHADOW_PIN = "1b80b2d85632c1862825cdbf5f3a10d4e1021efa1d0f0973d061d7b38bdc80be"


def open_directory(directory):
    # Pin every component, including the corpus root, without following links.
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_NONBLOCK
    fd = os.open(directory.anchor or ".", flags)
    try:
        for part in (directory.parts[1:] if directory.anchor else directory.parts):
            child = os.open(part, flags, dir_fd=fd)
            os.close(fd)
            fd = child
        return fd
    except BaseException:
        os.close(fd)
        raise


def version(info):
    require(stat.S_ISREG(info.st_mode) and 0 < info.st_size <= LIMIT)
    return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns, info.st_ctime_ns


def read_member(directory, name, expected, *, digest=None):
    # A FIFO substituted after enumeration must not wait for a writer.
    fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_NOCTTY,
                 dir_fd=directory)
    try:
        info = os.fstat(fd)
        require(version(info) == expected)
        with open(fd, "rb", closefd=False) as stream:
            if digest is None:
                value = stream.read(info.st_size)
                require(len(value) == info.st_size)
            else:
                value = None
                remaining = info.st_size
                digest.update(remaining.to_bytes(8))
                while remaining:
                    chunk = stream.read(min(HASH_CHUNK, remaining))
                    require(chunk)
                    digest.update(chunk)
                    remaining -= len(chunk)
            require(not stream.read(1))
        require(version(os.fstat(fd)) == expected)
        return value
    finally:
        os.close(fd)


def corpus(directory, *, fingerprints=False):
    snapshots, refs = {}, {}
    fd = open_directory(directory)
    try:
        with os.scandir(fd) as entries:
            for index, entry in enumerate(entries):
                require(index < MAX_ENTRIES)
                if entry.name.endswith(".snapshot.json"):
                    group = snapshots
                elif entry.name.endswith(".reference.json"):
                    group = refs
                else:
                    continue
                require(len(group) < 1024 and entry.name not in group)
                group[entry.name] = version(entry.stat(follow_symlinks=False))
        names = sorted(snapshots)
        references = [name.removesuffix(".snapshot.json") + ".reference.json" for name in names]
        require(names and set(references) == refs.keys())
        for name, reference in zip(names, references, strict=True):
            if fingerprints:
                pair = hashlib.sha256()
                read_member(fd, name, snapshots[name], digest=pair)
                read_member(fd, reference, refs[reference], digest=pair)
                yield pair.digest()
            else:
                yield [read_member(fd, name, snapshots[name]), read_member(fd, reference, refs[reference])]
    finally:
        os.close(fd)


def bind(data, reference):
    pair = hashlib.sha256()
    for content in (data, reference):
        pair.update(len(content).to_bytes(8))
        pair.update(content)
    return pair.digest()


def inventory(directory, max_rss, max_wall):
    require(type(max_rss) is int and type(max_wall) is int and min(max_rss, max_wall) > 0)
    digest = hashlib.sha256(f"renovo-shadow-v1/{max_rss}/{max_wall}/".encode())
    pins = list(corpus(directory, fingerprints=True))
    for pin in pins:
        digest.update(pin)
    return {"cases": len(pins), "sha256": digest.hexdigest()}, pins


def inspect(directory, max_rss, max_wall):
    return inventory(directory, max_rss, max_wall)[0]


def validate(target, spec):
    directory, max_rss, max_wall, approved = spec
    report, pins = inventory(directory, max_rss, max_wall)
    require(report["sha256"] == approved)
    executable = str(target.resolve(strict=True))
    expected = iter(pins)
    peak = slowest = 0
    for data, reference in corpus(directory):
        require(bind(data, reference) == next(expected, None))
        result = audit(data, load(reference), executable, 3, max_rss, max_wall)
        require(result["differences"] == result["warnings"] == 0 and not result["over_budget"])
        peak = max(peak, result["peak_rss_kib"])
        slowest = max(slowest, result["median_ms"])
        del data, reference
    require(next(expected, None) is None)
    # Reopen the corpus after replay. Earlier pairs can change while a later
    # benchmark runs, including during the final audit.
    require(inspect(directory, max_rss, max_wall) == report)
    return {**report, "peak_rss_kib": peak, "slowest_median_ms": slowest}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--max-rss-kib", type=int, required=True)
    parser.add_argument("--max-median-ms", type=int, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(inspect(args.directory, args.max_rss_kib, args.max_median_ms)))
    except (ValueError, OSError, OverflowError, subprocess.SubprocessError):
        parser.exit(1, "Invalid shadow inputs\n")
