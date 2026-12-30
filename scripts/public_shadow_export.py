"""Build offline shadow pairs using public npm files and the pinned upstream resolver."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, normalize, require
from public_corpus import read_files
from public_npm_oracle import INVENTORY, LOCK, MANIFEST, capture, inputs
import rollout_shadow


# Ordered commitment to the four reviewed npm histories, both range
# strategies, both catalog choices and the two planner budgets.
LIMITS = (65536, 2000)
PIN = "1b80b2d85632c1862825cdbf5f3a10d4e1021efa1d0f0973d061d7b38bdc80be"


def encode(value):
    return (json.dumps(value, sort_keys=True, separators=(",", ":")) + "\n").encode()


def pair(files, result, mode, locked_only):
    snapshot, rows = inputs(files, result, mode, locked_only)
    changes = result[mode + ("_locked" if locked_only else "_both")]["changes"]
    require(len(dict(changes)) == len(changes))
    updates = []
    for name, target in sorted(changes):
        _, _, current, _ = rows[name]
        require(current != target)
        dep = dict(name=name, file=MANIFEST, manager="npm", datasource="npm", current=current)
        updates.append(dict(dep=dep, next=target))
    # Upstream supplies the selected declarations. The grouping policy here
    # is a single explicit rule shared by both sides of the comparison.
    groups = [dict(name="combined", updates=updates)] if updates else []
    data = encode(snapshot)
    reference = dict(schema=1, revision=REVISION, snapshot_sha256=hashlib.sha256(data).hexdigest(),
                     warnings=[], groups=groups)
    normalize(reference, reference=True)
    return data, encode(reference)


def export(root, corpus, destination, *, binary=None):
    require(not os.path.lexists(destination))
    inventory = load(INVENTORY.read_bytes())
    require(len(inventory) == 4)
    cases = []
    for name, case in sorted(inventory.items()):
        require(name.isascii() and name.replace("-", "").isalnum())
        require(set(case["files"]) == {MANIFEST, LOCK})
        cases.append(read_files(corpus / name, case["files"]))
    reference = capture(root, cases)
    with TemporaryDirectory(dir=destination.parent) as temp:
        staging = Path(temp) / "pairs"
        staging.mkdir(mode=0o700)
        index = 0
        for files, result in zip(cases, reference, strict=True):
            for mode in ("auto", "bump"):
                for locked in (False, True):
                    snapshot, expected = pair(files, result, mode, locked)
                    stem = f"public-{index:02}"
                    (staging / (stem + ".snapshot.json")).write_bytes(snapshot)
                    (staging / (stem + ".reference.json")).write_bytes(expected)
                    index += 1
        report = rollout_shadow.inspect(staging, *LIMITS)
        require(report == {"cases": 16, "sha256": PIN})
        if binary is not None:
            validate_export(binary, staging, report)
        require(not os.path.lexists(destination))
        staging.rename(destination)
        return report


def validate_export(binary, destination, report):
    observed = rollout_shadow.validate(binary, (destination, *LIMITS, PIN))
    require(report == {"cases": observed["cases"], "sha256": observed["sha256"]})
    peak, median = observed["peak_rss_kib"], observed["slowest_median_ms"]
    require(type(peak) is int and 0 < peak <= LIMITS[0])
    require(type(median) in (float, int) and 0 <= median <= LIMITS[1])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--binary", type=Path, help="Also validate the pinned pairs with this trusted build")
    args = parser.parse_args()
    try:
        report = export(args.root.resolve(strict=True), args.corpus, args.destination, binary=args.binary)
        print(json.dumps(report))
    except (KeyError, TypeError, ValueError, OSError, subprocess.SubprocessError):
        parser.exit(1, "Public shadow capture failed\n")

