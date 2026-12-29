#!/usr/bin/env python3
"""Compare advisory npm lock-only candidates against pinned synthetic lookups."""

import argparse
import base64
import json
from pathlib import Path
import subprocess
import sys

from npm_ranges_oracle import CASES, capture, require, load, validate


def query(row):
    name, version = row["name"], row["locked"]
    declaration = {row["section"]: {name: row["requirement"]}}
    # Synthetic graph metadata only. No archive is fetched or approved.
    node = {
        "version": version,
        "resolved": f"https://registry.npmjs.org/{name}/-/{name}-{version}.tgz",
        "integrity": "sha512-" + base64.b64encode(bytes(64)).decode(),
    }
    lock = {"lockfileVersion": 3, "requires": True,
            "packages": {"": declaration, f"node_modules/{name}": node}}
    return {"schema": 1, "manifest": json.dumps(declaration), "lock": json.dumps(lock),
            "package": name, "releases": row["releases"]}


def compare(root, binary):
    data = CASES.read_bytes()
    report = capture(root, data)
    rows = [r for r in validate(data, report) if r["locked"]]
    require(len(rows) == 3)
    count = 0
    for row in rows:
        upstream = report["results"][row["name"]]["auto"]
        require(upstream["current"] == row["locked"])
        updates = upstream["updates"]
        require(all(u["lockOnly"] for u in updates))
        proc = subprocess.run([binary, "inspect-npm-lock"], env={}, check=True,
                              input=json.dumps(query(row)).encode(), capture_output=True, timeout=30)
        wanted = {"schema": 1, "locked": row["locked"], "lock_only": bool(updates),
                  "candidate": updates[0]["candidate"] if updates else None}
        actual = load(proc.stdout)
        require(not proc.stderr and actual == wanted and type(actual["lock_only"]) is bool)
        count += len(updates)
    require(count == 2)
    print(f"npm locked cases={len(rows)} lock_only={count} different=0")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/debug/renovo")
    args = parser.parse_args()
    try:
        compare(args.root.resolve(), args.binary)
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError):
        sys.exit("Invalid npm lock comparison or unavailable reference.")
