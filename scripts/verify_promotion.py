"""Audit a main promotion while its revision and checks are still current."""
import argparse
import fcntl
import json
import math
import os
from pathlib import Path
import platform
import stat
import subprocess
import sys

from activate import current
from release_checks import check, invalid_constant, unique_object
from rollout_shadow import inspect
from verify_candidates import input_directory, pair_line, receipt_identities, require_pin, review_digest
from verify_preview import require

LIMIT = 32768


def audit(raw, *, revision, directory, previous, pair, receipts, policy, corpus, shadow):
    require(0 < len(raw) <= LIMIT)
    doc = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_object, parse_constant=invalid_constant)
    require(isinstance(doc, dict) and set(doc) == {
        "previous", "current", "signed_pair", "checks", "evidence", "shadow"})
    arch = platform.machine()
    require(platform.system() == "Linux" and arch in ("x86_64", "aarch64"))
    for pin in (pair, policy, shadow):
        require_pin(pin)
    if previous != "empty":
        require_pin(previous)
    require(doc["previous"] == previous)
    signed = doc["signed_pair"]
    require(review_digest(pair_line(signed).encode("ascii"), revision) == pair)
    builds = receipt_identities(receipts, signed["sha256"])
    native = builds[0][arch]
    require(doc["current"] == native)
    evidence = doc["evidence"]
    require(isinstance(evidence, dict))
    rss, wall = evidence["max_rss_kib"], evidence["max_median_ms"]
    require(type(evidence["schema"]) is int and evidence == {
        "schema": 1, "arch": arch, "archive_sha256": signed["sha256"][arch],
        "policy_sha256": policy, "shadow_sha256": shadow,
        "max_rss_kib": rss, "max_median_ms": wall})
    # The independently reviewed shadow digest includes both limits.
    inventory = inspect(corpus, rss, wall)
    measured = doc["shadow"]
    require(isinstance(measured, dict) and set(measured) == {
        "cases", "sha256", "peak_rss_kib", "slowest_median_ms"})
    peak, slowest = measured["peak_rss_kib"], measured["slowest_median_ms"]
    require(type(measured["cases"]) is int and measured["cases"] == inventory["cases"] > 0
            and inventory["sha256"] == measured["sha256"] == shadow
            and type(peak) is int and 0 < peak <= rss
            and type(slowest) in (int, float) and math.isfinite(slowest) and 0 <= slowest <= wall)
    # Canonical JSON comparison distinguishes true and 1 even in nested job maps.
    require(pair_line(doc["checks"]) == pair_line(check(revision)))
    # The network review may take several minutes. Reopen the local
    # evidence before reporting success, outside the installation lock.
    require(inspect(corpus, rss, wall) == inventory)
    require(receipt_identities(receipts, signed["sha256"]) == builds)
    with input_directory(directory) as fd:
        info = os.fstat(fd)
        require(info.st_uid == os.geteuid() and stat.S_IMODE(info.st_mode) == 0o700)
        fcntl.flock(fd, fcntl.LOCK_SH | fcntl.LOCK_NB)
        root = Path("/proc/self/fd") / str(fd)
        require(os.readlink(root / "current") == native)
        require((root / native).lstat().st_size <= 64 << 20)
        require(current(root) == native and os.path.samestat(info, directory.lstat()))
    return {"schema": 1, "revision": revision, "arch": arch, "binary_sha256": native,
            "cases": inventory["cases"]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("revision")
    parser.add_argument("directory", type=Path)
    parser.add_argument("--previous", required=True)
    parser.add_argument("--pair", required=True)
    parser.add_argument("--receipts", type=Path, nargs=2, required=True, metavar=("X86", "ARM"))
    parser.add_argument("--policy", required=True)
    parser.add_argument("--corpus", type=Path, required=True)
    parser.add_argument("--shadow", required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(audit(sys.stdin.buffer.read(LIMIT + 1), **vars(args)), sort_keys=True))
    except (KeyError, OSError, ValueError, TypeError, OverflowError, RecursionError, subprocess.SubprocessError):
        parser.exit(1, "Promotion receipt could not be confirmed\n")
