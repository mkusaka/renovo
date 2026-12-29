#!/usr/bin/env python3
"""Compute a commitment over files already approved by an independent reviewer.

No Git, subprocesses, network, stdin, branch creation or automatic approval.
An operator must verify provenance and policy before using the digest.
"""
import argparse
import hashlib
import os
import re
import stat
import sys

LOCKS = {"npm": "package-lock.json", "pnpm": "pnpm-lock.yaml", "yarn": "yarn.lock"}
LIMIT = 16 * 1024 * 1024


def field(digest, data):
    digest.update(len(data).to_bytes(8, "big"))
    digest.update(data)


def read_file(path, limit):
    # Keep original line endings and final newlines. Ignore no invalid bytes.
    with open(path, "rb", opener=lambda p, flags: os.open(
            p, flags | os.O_NOFOLLOW | os.O_NONBLOCK)) as stream:
        start = os.fstat(stream.fileno())
        if not stat.S_ISREG(start.st_mode) or not 0 < start.st_size <= limit:
            raise ValueError
        data = stream.read(start.st_size + 1)
        end = os.fstat(stream.fileno())
        if (len(data) != start.st_size or end.st_size != start.st_size or
                start.st_mtime_ns != end.st_mtime_ns or start.st_ctime_ns != end.st_ctime_ns):
            raise ValueError
    data.decode("utf-8")
    return data


def commitment(manager, mode, base, config, original_manifest, original_lock,
               approved_manifest, approved_lock):
    if (manager not in LOCKS or mode not in ("all", "selected") or
            not re.fullmatch(r"[0-9a-f]{40}(?:[0-9a-f]{24})?", base) or not base.strip("0")):
        raise ValueError
    digest = hashlib.sha256()
    for value in ("renovo-dev-pins-v1", LOCKS[manager], mode, base):
        field(digest, value.encode("ascii"))
    for inputs in ((config, original_manifest, original_lock), (approved_manifest, approved_lock)):
        remaining = LIMIT
        for path in inputs:
            data = read_file(path, remaining)
            field(digest, data)
            remaining -= len(data)
            del data
    return digest.hexdigest()


class Parser(argparse.ArgumentParser):
    def error(self, message):
        self.exit(2, "Invalid review arguments. See --help.\n")


def main():
    parser = Parser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--manager", choices=sorted(LOCKS), required=True)
    parser.add_argument("--mode", choices=("all", "selected"), required=True)
    parser.add_argument("--base", required=True)
    for name in ("config", "original-manifest", "original-lock", "approved-manifest", "approved-lock"):
        parser.add_argument("--" + name, required=True, metavar="FILE")
    args = parser.parse_args()
    try:
        result = commitment(**vars(args))
    except (OSError, ValueError, AttributeError):
        print("Invalid review inputs or unsupported platform", file=sys.stderr)
        return 1
    print(result)
    return 0


if __name__ == "__main__":
    sys.exit(main())
