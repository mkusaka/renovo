#!/usr/bin/env python3
"""Compare an externally captured reference with an offline Renovo plan."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
from collections import Counter

from upstream import REVISION


def require(condition):
    if not condition:
        raise ValueError("invalid comparison input")


def unique(entries):
    result = dict(entries)
    require(len(result) == len(entries))
    return result


def load(data):
    obj = json.loads(data, object_pairs_hook=unique)
    require(isinstance(obj, dict))
    return obj


def updates(rows):
    require(isinstance(rows, list) and rows)
    result = []
    for row in rows:
        require(isinstance(row, dict) and set(row) == {"dep", "next"})
        dep = row["dep"]
        keys = ("manager", "datasource", "name", "current", "file")
        require(isinstance(dep, dict) and set(dep) == set(keys))
        item = tuple(dep[k] for k in keys) + (row["next"],)
        require(all(isinstance(field, str) and field for field in item))
        result.append(item)
    return result


def normalize(report, *, reference, require_checked_files=False):
    require(type(report["schema"]) is int and report["schema"] == 1)
    require(isinstance(report["groups"], list))
    require(isinstance(report["warnings"], list))
    require(all(isinstance(w, str) for w in report["warnings"]))
    groups = []
    for group in report["groups"]:
        require(isinstance(group, dict) and isinstance(group["name"], str))
        if reference:
            rows = updates(group["updates"])
        else:
            jobs = group["jobs"]
            require(isinstance(jobs, list) and jobs)
            partitions = set()
            rows = []
            for job in jobs:
                require(isinstance(job, dict) and set(job) == {"manager", "workspace", "updates"})
                key = job["manager"], job["workspace"]
                require(all(isinstance(x, str) and x for x in key))
                require(key not in partitions)
                partitions.add(key)
                for row in updates(job["updates"]):
                    file = row[4]
                    require(not any(part in ("", ".", "..") for part in file.split("/")))
                    require(not any(c in file for c in ("\\", ":")))
                    require(key == (row[0], file.rpartition("/")[0] or "."))
                    rows.append(row)
            if require_checked_files:
                paths = sorted({row[4] for row in rows})
                require(group.get("checked_files") == paths)
                require(len({(row[4], row[0], row[2]) for row in rows}) == len(rows))
                for path in paths:
                    require(not any(ord(c) < 32 or 127 <= ord(c) <= 159 for c in path))
                    require(all(part.rstrip(". ").lower() != ".git" for part in path.split("/")))
        groups.append((group["name"], tuple(sorted(rows))))
    return Counter(groups), Counter(report["warnings"])


def compare(snapshot, reference, binary):
    require(reference["revision"] == REVISION)
    require(reference["snapshot_sha256"] == hashlib.sha256(snapshot).hexdigest())
    expected = normalize(reference, reference=True)
    proc = subprocess.run([binary, "plan"], input=snapshot, capture_output=True,
                          check=True, timeout=60, env={})
    actual = normalize(load(proc.stdout), reference=False)
    for name, left, right in zip(("groups", "warnings"), expected, actual):
        print(f"{name}: missing={(left - right).total()} unexpected={(right - left).total()}")
    return int(expected != actual)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("snapshot", type=Path)
    parser.add_argument("reference", type=Path)
    parser.add_argument("--binary", default="renovo")
    args = parser.parse_args()
    try:
        return compare(args.snapshot.read_bytes(), load(args.reference.read_bytes()), args.binary)
    except (OSError, ValueError, KeyError, TypeError, RecursionError, subprocess.SubprocessError):
        print("Invalid capture, mismatched provenance, or plan execution failed.", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
