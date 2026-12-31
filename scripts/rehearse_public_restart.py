"""Start fresh planners through a disposable selector before, after and across rollback."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

import activate
from compare import load, normalize, require
from public_performance import executable, verify_executable
from rehearse_public_switch import private_installation
from rollout_shadow import PUBLIC_SHADOW_LIMITS, PUBLIC_SHADOW_PIN, bind, corpus, inventory
from shadow import OUTPUT_LIMIT
from upstream import REVISION


PROCESS_SECONDS = 15


def run_selected(root, selected, data):
    """Confirm the executable inode before sending stdin to a fresh process."""
    require(activate.current(root) == selected)

    def check_image(child):
        image = Path("/proc") / str(child.pid) / "exe"
        require(image.samefile(root / selected))

    output = activate.run_probe([root / "current", "plan"], input=data, env={},
                                timeout=PROCESS_SECONDS, output_limit=OUTPUT_LIMIT, before_io=check_image)
    require(output)
    require(activate.current(root) == selected)
    return output


def rehearse(previous, candidate, directory, scratch):
    require(sys.platform == "linux")
    activate.service_uid()
    scratch = scratch.resolve(strict=True)
    directory = Path.cwd() / directory
    previous, before, previous_version = executable(previous)
    candidate, after, candidate_version = executable(candidate)
    require(before != after)
    max_rss, max_wall = PUBLIC_SHADOW_LIMITS
    reviewed, pins = inventory(directory, max_rss, max_wall)
    require(reviewed == {"cases": 16, "sha256": PUBLIC_SHADOW_PIN} and len(pins) == 16)
    shadow = (directory, max_rss, max_wall, PUBLIC_SHADOW_PIN)

    with private_installation(scratch) as root:
        def activate_and_restart(expected, binary, selected):
            with binary.open("rb") as stream:
                size = os.fstat(stream.fileno()).st_size
                receipt = activate.switch_stream(root, expected, stream, size, selected, shadow=shadow)
            require(receipt == {"previous": expected, "current": selected})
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
        upgraded = activate_and_restart(before, candidate, after)
        restored = activate_and_restart(after, previous, before)
        require(restored == baseline)
        for key in (before, after):
            activate.installed(root / key)
    verify_executable(previous, previous_version)
    verify_executable(candidate, candidate_version)
    return dict(schema=1, cases=len(pins), fresh_processes=len(baseline) + len(upgraded) + len(restored),
                verified_selections=3, rollback_exact_reports=len(restored),
                upgrade_exact_reports=sum(a == b for a, b in zip(baseline, upgraded, strict=True)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("previous", type=Path, help="trusted previous local build")
    parser.add_argument("candidate", type=Path, help="trusted candidate local build")
    parser.add_argument("corpus", type=Path, help="approved public npm snapshot/reference pairs")
    parser.add_argument("--scratch", type=Path, default=Path.cwd(), help="private rehearsal parent")
    args = parser.parse_args()
    try:
        print(json.dumps(rehearse(args.previous, args.candidate, args.corpus, args.scratch), sort_keys=True))
        return 0
    except (KeyError, OSError, TypeError, ValueError, RecursionError, subprocess.SubprocessError):
        print("Public restart rehearsal failed", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
