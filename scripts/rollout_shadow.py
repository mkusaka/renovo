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


def read_member(directory, name, expected):
    # A FIFO substituted after enumeration must not wait for a writer.
    fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_NOCTTY,
                 dir_fd=directory)
    try:
        info = os.fstat(fd)
        require(version(info) == expected)
        with open(fd, "rb", closefd=False) as stream:
            value = stream.read(info.st_size + 1)
        require(len(value) == info.st_size and version(os.fstat(fd)) == expected)
        return value
    finally:
        os.close(fd)


def corpus(directory):
    snapshots, refs = {}, {}
    fd = open_directory(directory)
    try:
        with os.scandir(fd) as entries:
            for entry in entries:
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
    pins = [bind(*pair) for pair in corpus(directory)]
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
    for (data, reference), pin in zip(corpus(directory), pins, strict=True):
        require(bind(data, reference) == pin)
        result = audit(data, load(reference), executable, 3, max_rss, max_wall)
        require(result["differences"] == result["warnings"] == 0 and not result["over_budget"])
    return report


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
