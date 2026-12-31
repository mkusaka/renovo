"""Join hosted dispatch evidence with an independently approved local archive pair."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tarfile

from candidate_jobs import audit as audit_jobs
from package import inventory
from verify_candidates import (
    check_pair,
    input_directory,
    member,
    pair_digest,
    receipt_identities,
    require_pin,
    review_digest,
    reviewed_checkout,
)
from verify_preview import require


def inventory_digest():
    with input_directory(Path(".")) as directory, member(directory, "Cargo.lock", 64 << 20) as (stream, size):
        raw = stream.read(size + 1)
        require(len(raw) == size)
    encoded = json.dumps(inventory(raw.decode("utf-8")), indent=2, sort_keys=True) + "\n"
    return hashlib.sha256(encoded.encode()).hexdigest()


def audit(directory, revision, run_id, summary, approval, receipts):
    """Check bytes and hosted job evidence without executing either candidate."""
    require_pin(approval)
    require(review_digest(summary, revision) == approval)
    reviewed = json.loads(summary.decode("utf-8"))
    require(type(run_id) is int and run_id == reviewed["signing_run"]["id"])
    reviewed_checkout(revision)
    expected = receipt_identities(receipts, reviewed["sha256"])
    expected_binaries, expected_inventory = expected
    require(inventory_digest() == expected_inventory)

    hosted = audit_jobs(revision, run_id, summary=summary)
    with check_pair(directory, revision, run=(run_id, hosted["attempt"]), approval=approval) as verified:
        signed, binaries, _ = verified
        require(pair_digest(signed) == approval and binaries == expected_binaries)
        require(audit_jobs(revision, run_id, summary=summary) == hosted)
        require(receipt_identities(receipts, reviewed["sha256"]) == expected)
        reviewed_checkout(revision)
        require(inventory_digest() == expected_inventory)
    return dict(schema=1, revision=revision, run_id=run_id, run_attempt=hosted["attempt"],
                signing_attempt=reviewed["signing_run"]["attempt"],
                verified_architectures=len(binaries), verified_jobs=len(hosted["jobs"]))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="private directory containing both downloaded archives")
    parser.add_argument("revision")
    parser.add_argument("run_id", type=int)
    parser.add_argument("--approved-pair", required=True, help="independently approved pair digest")
    parser.add_argument("--build-receipts", type=Path, nargs=2, required=True, metavar=("X86_64", "AARCH64"))
    args = parser.parse_args()
    try:
        result = audit(args.directory, args.revision, args.run_id, sys.stdin.buffer.read(4097),
                       args.approved_pair, args.build_receipts)
        print(json.dumps(result, sort_keys=True))
        return 0
    except (EOFError, OSError, ValueError, KeyError, TypeError, RecursionError,
            tarfile.TarError, subprocess.SubprocessError):
        print("Signed dispatch evidence could not be confirmed", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
