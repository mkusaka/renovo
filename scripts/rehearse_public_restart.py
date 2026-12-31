"""Start fresh planners through a disposable selector before, after and across rollback."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import statistics
import subprocess
import tarfile
import time
import sys

import activate
from compare import load, normalize, require
from public_performance import executable, verify_executable
from rehearse_public_switch import private_installation
from rollout_shadow import PUBLIC_SHADOW_LIMITS, PUBLIC_SHADOW_PIN, bind, corpus, inventory
from shadow import OUTPUT_LIMIT
from upstream import REVISION
from verify_candidates import input_directory, member
from verify_preview import MACHINES, build_prefixes, verify_stream


PROCESS_SECONDS = 15


def run_selected(root, selected, data, *, transition=None, successor=None):
    """Confirm the executable inode before sending stdin to a fresh process."""
    require(activate.current(root) == selected)

    require((transition is None) == (successor is None))

    def check_image(child):
        image = Path("/proc") / str(child.pid) / "exe"
        require(image.samefile(root / selected))
        if transition is not None:
            transition()
            require(activate.current(root) == successor and successor != selected)
            require(image.samefile(root / selected))

    output = activate.run_probe([root / "current", "plan"], input=data, env={},
                                timeout=PROCESS_SECONDS, output_limit=OUTPUT_LIMIT, before_io=check_image)
    require(output)
    require(activate.current(root) == (successor if transition is not None else selected))
    return output


def package_receipt(dist, binary, expected):
    """Bind a local, same-inventory package to the actual switch input."""
    arch = platform.machine()
    require(arch in MACHINES)
    with input_directory(dist) as fd, member(fd, "renovo.tar.gz", 64 << 20) as (archive, _), \
            member(fd, "SHA256SUMS", 128) as (manifest, size), binary.open("rb") as stream:
        checksum = manifest.read(size + 1)
        require(len(checksum) == size)
        result = verify_stream(archive, checksum, stream, build_prefixes(), arch)
        require(result["binary_sha256"] == expected)
        return result


def rehearse(previous, candidate, directory, scratch, *, overlap=False, packages=None):
    require(sys.platform == "linux")
    activate.service_uid()
    scratch = scratch.resolve(strict=True)
    directory = Path.cwd() / directory
    previous, before, previous_version = executable(previous)
    candidate, after, candidate_version = executable(candidate)
    require(before != after)
    if packages is not None:
        old_dist, new_dist = packages
        old_receipt = package_receipt(old_dist, previous, before)
        new_receipt = package_receipt(new_dist, candidate, after)
    max_rss, max_wall = PUBLIC_SHADOW_LIMITS
    reviewed, pins = inventory(directory, max_rss, max_wall)
    require(reviewed == {"cases": 16, "sha256": PUBLIC_SHADOW_PIN} and len(pins) == 16)
    shadow = (directory, max_rss, max_wall, PUBLIC_SHADOW_PIN)

    with private_installation(scratch) as root:
        def switch(expected, binary, selected):
            with binary.open("rb") as stream:
                size = os.fstat(stream.fileno()).st_size
                receipt = activate.switch_stream(root, expected, stream, size, selected, shadow=shadow)
            require(receipt == {"previous": expected, "current": selected})

        def activate_and_restart(expected, binary, selected, prior=None):
            if overlap and prior is not None:
                # The old process waits on stdin while the selector changes.
                data, raw = next(iter(corpus(directory)))
                require(bind(data, raw) == pins[0])
                output = run_selected(root, expected, data, successor=selected,
                                      transition=lambda: switch(expected, binary, selected))
                require(hashlib.sha256(output).digest() == prior[0])
            else:
                switch(expected, binary, selected)
            reports = []
            for (data, raw), pin in zip(corpus(directory), pins, strict=True):
                require(bind(data, raw) == pin)
                reference = load(raw)
                require(reference["revision"] == REVISION
                        and reference["snapshot_sha256"] == hashlib.sha256(data).hexdigest())
                output = run_selected(root, selected, data)
                groups, warnings = normalize(load(output), reference=False, require_checked_files=True)
                require(not warnings and (groups, warnings) == normalize(reference, reference=True))
                reports.append(hashlib.sha256(output).digest())
            require(inventory(directory, max_rss, max_wall) == (reviewed, pins))
            require(activate.current(root) == selected)
            require(not any(root.glob("pending-*")) and not any(root.glob("staging-*")))
            return reports

        baseline = activate_and_restart("empty", previous, before)
        upgraded = activate_and_restart(before, candidate, after, baseline)
        restored = activate_and_restart(after, previous, before, upgraded)
        require(restored == baseline)
        for key in (before, after):
            activate.installed(root / key)
    if packages is not None:
        require(package_receipt(old_dist, previous, before) == old_receipt)
        require(package_receipt(new_dist, candidate, after) == new_receipt)
    verify_executable(previous, previous_version)
    verify_executable(candidate, candidate_version)
    report = dict(schema=1, cases=len(pins), fresh_processes=len(baseline) + len(upgraded) + len(restored),
                verified_selections=3, rollback_exact_reports=len(restored),
                upgrade_exact_reports=sum(a == b for a, b in zip(baseline, upgraded, strict=True)))
    if overlap:
        report["overlap_exact_reports"] = 2
    if packages is not None:
        report["local_previews"] = dict(previous=old_receipt, candidate=new_receipt)
    return report


def repeat(args):
    """Compare package receipts between complete, disposable installations."""
    require(type(args.cycles) is int and 1 <= args.cycles <= 20)
    require(args.cycles == 1 or (args.packages is not None and args.overlap))
    durations = []
    expected = None
    if args.cycles > 1:
        descriptors = len(os.listdir("/proc/self/fd"))
    for _ in range(args.cycles):
        start = time.monotonic_ns()
        report = rehearse(args.previous, args.candidate, args.corpus, args.scratch,
                          overlap=args.overlap, packages=args.packages)
        if args.cycles == 1:
            return report
        require(expected is None or report == expected)
        expected = report
        require(len(os.listdir("/proc/self/fd")) == descriptors)
        # This single-threaded CLI owns its children. Observe without reaping.
        try:
            os.waitid(os.P_ALL, 0, os.WEXITED | os.WNOHANG | os.WNOWAIT)
        except ChildProcessError:
            pass
        else:
            raise ValueError("remaining child")
        durations.append(time.monotonic_ns() - start)
    return dict(schema=1, cycles=args.cycles, per_cycle=expected, descriptors=descriptors,
                median_ms=round(statistics.median(durations) / 1e6, 3),
                max_ms=round(max(durations) / 1e6, 3))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("previous", type=Path, help="trusted previous local build")
    parser.add_argument("candidate", type=Path, help="trusted candidate local build")
    parser.add_argument("corpus", type=Path, help="approved public npm snapshot/reference pairs")
    parser.add_argument("--scratch", type=Path, default=Path.cwd(), help="private rehearsal parent")
    parser.add_argument("--overlap", action="store_true", help="keep a planner open across each switch")
    parser.add_argument("--packages", type=Path, nargs=2, metavar=("OLD_DIST", "NEW_DIST"),
                        help="check both local preview directories before and after rehearsal")
    parser.add_argument("--cycles", type=int, default=1, choices=range(1, 21), metavar="1..20",
                        help="repeat the paired package and overlap check")
    args = parser.parse_args()
    try:
        print(json.dumps(repeat(args), sort_keys=True))
        return 0
    except (KeyError, OSError, EOFError, tarfile.TarError, TypeError, ValueError, RecursionError, subprocess.SubprocessError):
        print("Public restart rehearsal failed", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
