"""Bind a read-only deployment check to an independently reviewed corpus."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

from compare import load, require
from shadow import audit


def corpus(directory):
    require(directory.is_dir() and not directory.is_symlink())
    snapshots = sorted(directory.glob("*.snapshot.json"))
    refs = [p.with_suffix("").with_suffix(".reference.json") for p in snapshots]
    require(0 < len(snapshots) <= 1024 and set(refs) == set(directory.glob("*.reference.json")))
    for files in zip(snapshots, refs, strict=True):
        pair = []
        for path in files:
            require(not path.is_symlink() and path.is_file())
            with path.open("rb") as source:
                value = source.read((16 << 20) + 1)
            require(0 < len(value) <= 16 << 20)
            pair.append(value)
        yield pair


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
