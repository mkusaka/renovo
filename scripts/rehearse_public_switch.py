"""Rehearse a local upgrade and rollback against the approved public npm plans."""
import argparse
from contextlib import contextmanager
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from time import monotonic_ns

import activate
from public_performance import executable, verify_executable
from rollout_shadow import PUBLIC_SHADOW_LIMITS, PUBLIC_SHADOW_PIN, inspect
from verify_preview import require


@contextmanager
def private_installation(scratch):
    with tempfile.TemporaryDirectory(dir=scratch) as work:
        # Keep temporary shadow inputs and the disposable installation together.
        original = tempfile.tempdir
        tempfile.tempdir = work
        try:
            yield Path(work)
        finally:
            tempfile.tempdir = original


def rehearse(previous, candidate, corpus, scratch):
    """Verify selection, explicit holds, idempotent replay and rollback."""
    require(sys.platform == "linux")
    activate.service_uid()
    scratch = scratch.resolve(strict=True)
    corpus = Path.cwd() / corpus
    previous, before, previous_version = executable(previous)
    candidate, after, candidate_version = executable(candidate)
    require(before != after)
    max_rss, max_wall = PUBLIC_SHADOW_LIMITS
    require(inspect(corpus, max_rss, max_wall) == {"cases": 16, "sha256": PUBLIC_SHADOW_PIN})
    approved = (corpus, max_rss, max_wall, PUBLIC_SHADOW_PIN)
    wrong = (corpus, max_rss, max_wall, "0" * 64)

    with private_installation(scratch) as root:
        def switch(expected, binary, digest, shadow):
            with binary.open("rb") as stream:
                size = os.fstat(stream.fileno()).st_size
                return activate.switch_stream(root, expected, stream, size, digest, shadow=shadow)

        def check_selection(selected):
            require(activate.current(root) == selected)
            require(not any(root.glob("pending-*")) and not any(root.glob("staging-*")))

        def move(expected, binary, digest):
            receipt = switch(expected, binary, digest, approved)
            require(receipt == {"previous": expected, "current": digest})
            check_selection(digest)

        def hold(expected, binary, digest, shadow, selected):
            try:
                switch(expected, binary, digest, shadow)
            except ValueError:
                check_selection(selected)
                return
            raise ValueError("unexpected switch acknowledgement")

        move("empty", previous, before)
        hold(before, candidate, after, wrong, before)
        activate.installed(root / after)
        move(before, candidate, after)
        selector = (root / "current").lstat()
        move(after, candidate, after)
        require(os.path.samestat((root / "current").lstat(), selector))
        hold(before, previous, before, approved, after)
        # Measure the rollback through its durable switch receipt and verified
        # selector, including the public shadow audit performed by the switch.
        rollback_start = monotonic_ns()
        move(after, previous, before)
        rollback_ns = monotonic_ns() - rollback_start
        require(rollback_ns > 0)
        for digest in (before, after):
            activate.installed(root / digest)

    verify_executable(previous, previous_version)
    verify_executable(candidate, candidate_version)
    return dict(schema=1, cases=16, successful_switches=3, idempotent_replays=1,
                rejected_attempts=2, rollback=True, rollback_ns=rollback_ns,
                rollback_verified_builds=2)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("previous", type=Path, help="trusted previous local build")
    parser.add_argument("candidate", type=Path, help="trusted candidate local build")
    parser.add_argument("corpus", type=Path, help="approved public npm snapshot/reference pairs")
    parser.add_argument("--scratch", type=Path, default=Path.cwd(),
                        help="directory for the disposable installation and shadow scratch")
    args = parser.parse_args()
    try:
        report = rehearse(args.previous, args.candidate, args.corpus, args.scratch)
        print(json.dumps(report, sort_keys=True))
        return 0
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        print("Public switch rehearsal failed", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
