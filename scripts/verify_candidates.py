"""Verify both signed previews from a reviewed, clean source checkout."""
import argparse
from contextlib import ExitStack, contextmanager
import hashlib
import json
import os
import stat
from pathlib import Path
import re
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory

from release_checks import REPO as REPOSITORY, REPO_ID, invalid_constant, unique_object
from verify_preview import MACHINES, check_contents, require


WORKFLOW = REPOSITORY + "/.github/workflows/candidate.yml"
WORKFLOW_REF = WORKFLOW + "@refs/heads/main"
WORKFLOW_URI = "https://github.com/" + WORKFLOW_REF
INVOCATION = re.compile(re.escape(f"https://github.com/{REPOSITORY}/actions/runs/")
                        + r"([1-9][0-9]{0,19})/attempts/([1-9][0-9]{0,19})")


class PairApprovalError(ValueError):
    """No independently approved pair is available for selection."""


def require_pin(pin):
    if not isinstance(pin, str) or not re.fullmatch("[0-9a-f]{64}", pin) or not pin.strip("0"):
        raise PairApprovalError()


def pair_line(report):
    return json.dumps(report, sort_keys=True, separators=(", ", ": ")) + "\n"


def pair_digest(report):
    return hashlib.sha256(pair_line(report).encode("ascii")).hexdigest()


def compare_receipts(paths, hashes):
    """Cross-check the operator's native build log excerpts before emitting a pin."""
    binaries, _ = receipt_identities(paths, hashes)
    return binaries


def receipt_identities(paths, hashes):
    """Return both binary identities and their common lockfile inventory digest."""
    require(len(paths) == 2)
    binaries, inventories = {}, set()
    for arch, path in zip(("x86_64", "aarch64"), paths, strict=True):
        with input_directory(path.parent) as directory, member(directory, path.name, 4096) as (stream, size):
            raw = stream.read(4097)
            require(len(raw) == size)
        receipt = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_object, parse_constant=invalid_constant)
        require(isinstance(receipt, dict) and set(receipt) == {
            "schema", "arch", "archive_sha256", "binary_sha256", "sbom_sha256"})
        require(type(receipt["schema"]) is int and receipt["schema"] == 1 and receipt["arch"] == arch)
        require(receipt["archive_sha256"] == hashes[arch])
        require_pin(receipt["binary_sha256"])
        require_pin(receipt["sbom_sha256"])
        binaries[arch] = receipt["binary_sha256"]
        inventories.add(receipt["sbom_sha256"])
    require(len(set(binaries.values())) == 2 and len(inventories) == 1)
    return binaries, inventories.pop()


def review_digest(raw, revision, *, receipts=None):
    """Normalize one independently retrieved, operator-reviewed summary."""
    require(0 < len(raw) <= 4096)
    report = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_object, parse_constant=invalid_constant)
    require(isinstance(report, dict) and set(report) == {"revision", "sha256", "signing_run"})
    require(re.fullmatch("(?:[0-9a-f]{40}|[0-9a-f]{64})", revision)
            and revision.strip("0") and report["revision"] == revision)
    hashes = report["sha256"]
    require(isinstance(hashes, dict) and set(hashes) == set(MACHINES))
    for value in hashes.values():
        require_pin(value)
    require(len(set(hashes.values())) == len(MACHINES))
    signing = report["signing_run"]
    require(isinstance(signing, dict) and set(signing) == {"id", "attempt"})
    require(all(type(value) is int and 0 < value < 10**20 for value in signing.values()))
    if receipts is not None:
        compare_receipts(receipts, hashes)
    return pair_digest(report)


def invocations(data, revision):
    """Read certified invocation identities from successful gh verification only."""
    require(0 < len(data) <= 8 << 20)
    rows = json.loads(data.decode("utf-8"), object_pairs_hook=unique_object, parse_constant=invalid_constant)
    require(isinstance(rows, list) and 0 < len(rows) <= 100)
    results = set()
    for row in rows:
        # Workflow-provided predicate fields are not identity evidence.
        cert = row
        for key in ("verificationResult", "signature", "certificate"):
            require(isinstance(cert, dict))
            cert = cert.get(key)
        require(isinstance(cert, dict) and cert.get("sourceRepositoryIdentifier") == str(REPO_ID)
                and cert.get("buildTrigger") == "workflow_dispatch")
        # The dispatch workflow and the signing job can have distinct
        # identities in a reusable workflow. Only direct builds are reviewed.
        for role in ("buildConfig", "buildSigner"):
            require(cert.get(role + "URI") == WORKFLOW_URI and cert.get(role + "Digest") == revision)
        uri = cert.get("runInvocationURI")
        require(isinstance(uri, str))
        match = INVOCATION.fullmatch(uri)
        require(match)
        results.add((int(match[1]), int(match[2])))
    return results


def candidate_run():
    if os.environ.get("GITHUB_ACTIONS") != "true":
        return None
    require(os.environ.get("GITHUB_WORKFLOW_REF") == WORKFLOW_REF
            and os.environ.get("GITHUB_EVENT_NAME") == "workflow_dispatch")
    run = os.environ.get("GITHUB_RUN_ID", "")
    attempt = os.environ.get("GITHUB_RUN_ATTEMPT", "")
    require(all(re.fullmatch("[1-9][0-9]{0,19}", item) for item in (run, attempt)))
    return int(run), int(attempt)


def authenticate(file, revision):
    proc = subprocess.run([
        "gh", "attestation", "verify", str(file), "--repo", REPOSITORY,
        "--signer-workflow", WORKFLOW,
        "--source-digest", revision, "--source-ref", "refs/heads/main",
        "--predicate-type", "https://slsa.dev/provenance/v1",
        "--deny-self-hosted-runners", "--format", "json",
    ], stdin=subprocess.DEVNULL, capture_output=True, timeout=90, check=True)
    return invocations(proc.stdout, revision)


def check(root, revision, *, run=None):
    with check_pair(root, revision, run=run) as (report, _, _):
        return report


@contextmanager
def input_directory(root):
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_NONBLOCK
    directory = os.open(root.anchor or ".", flags)
    try:
        for part in (root.parts[1:] if root.anchor else root.parts):
            child = os.open(part, flags, dir_fd=directory)
            os.close(directory)
            directory = child
        yield directory
    finally:
        os.close(directory)


@contextmanager
def member(directory, name, limit):
    flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK | os.O_NOCTTY
    fd = os.open(name, flags, dir_fd=directory)
    try:
        before = os.fstat(fd)
        require(stat.S_ISREG(before.st_mode) and 0 < before.st_size <= limit)
        with os.fdopen(fd, "rb", closefd=False) as stream:
            yield stream, before.st_size
        after = os.fstat(fd)
        require(before.st_size == after.st_size and before.st_ctime_ns == after.st_ctime_ns)
    finally:
        os.close(fd)


def copy_archive(stream, size, target):
    digest = hashlib.sha256()
    with target.open("xb") as out:
        remaining = size
        while remaining:
            chunk = stream.read(min(remaining, 65536))
            require(chunk)
            digest.update(chunk)
            out.write(chunk)
            remaining -= len(chunk)
        require(not stream.read(1))
    return digest.hexdigest()


@contextmanager
def check_pair(root, revision, *, run=None, approval=None):
    require(re.fullmatch("(?:[0-9a-f]{40}|[0-9a-f]{64})", revision) and revision.strip("0"))
    results = {}
    binaries = {}
    with ExitStack() as stack:
        # Verify the same private copy that will be inspected. No artifact code runs.
        copies = {}
        manifests = {}
        with input_directory(root) as base:
            for arch in MACHINES:
                private = Path(stack.enter_context(TemporaryDirectory())) / "renovo.tar.gz"
                flags = os.O_RDONLY | os.O_NOFOLLOW | os.O_DIRECTORY | os.O_NONBLOCK
                directory = os.open("renovo-linux-" + arch, flags, dir_fd=base)
                try:
                    with member(directory, private.name, 64 << 20) as (stream, size):
                        results[arch] = copy_archive(stream, size, private)
                    with member(directory, "SHA256SUMS", 256) as (stream, size):
                        manifests[arch] = stream.read(257)
                        require(len(manifests[arch]) == size)
                    copies[arch] = private
                finally:
                    os.close(directory)
        # No supplied path is reopened during either attestation check.
        verified = [authenticate(private, revision) for private in copies.values()]
        shared = set.intersection(*verified)
        if run is not None:
            # A verifier-only rerun can reuse a complete earlier signing
            # attempt from this run, never two different signing attempts.
            shared = {pair for pair in shared if pair[0] == run[0] and pair[1] <= run[1]}
        require(shared)
        # A newer signing of identical bytes must neither override nor
        # invalidate a specifically approved, still authenticated pair.
        for run_id, attempt in sorted(shared, reverse=True):
            report = {"revision": revision, "sha256": results,
                      "signing_run": {"id": run_id, "attempt": attempt}}
            if approval is None or pair_digest(report) == approval:
                break
        else:
            raise PairApprovalError()
        # Finish both external commands before reading either archive.
        # Reject substitutions during the other architecture's check too.
        for arch, private in copies.items():
            with input_directory(private.parent) as directory:
                with member(directory, private.name, 64 << 20) as (stream, _):
                    require(hashlib.file_digest(stream, "sha256").hexdigest() == results[arch])
                    stream.seek(0)
                    binaries[arch] = check_contents(stream, results[arch], manifests[arch], arch, None)
        yield report, binaries, copies


def reviewed_checkout(revision):
    # Git must inspect the directory from which the verifier reads its
    # reference files. Never inherit another worktree, index or GH_TOKEN.
    env = dict(PATH=os.environ["PATH"], GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
               GIT_NO_REPLACE_OBJECTS="1", GIT_NO_LAZY_FETCH="1", GIT_TERMINAL_PROMPT="0")

    def git(*args):
        return subprocess.run(["git", "-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", *args],
                              env=env, capture_output=True, stdin=subprocess.DEVNULL,
                              timeout=15, check=True).stdout

    require(git("rev-parse", "--show-prefix", "HEAD") == b"\n" + revision.encode() + b"\n")
    require(not git("status", "--porcelain", "--untracked-files=all"))
    # Lowercase tags mean assume-unchanged. Sparse entries carry S.
    entries = git("ls-files", "-v", "-z").split(b"\0")
    require(all(item.startswith(b"H ") for item in entries if item))
    # Clean filters can hide byte changes from status. Reject symlinks
    # and compare the actual payload inputs to the reviewed Git blobs.
    with input_directory(Path(".")) as directory:
        for name in ("Cargo.lock", "LICENSE", "README.md"):
            with member(directory, name, 64 << 20) as (stream, size):
                blob = git("cat-file", "blob", revision + ":" + name)
                require(len(blob) == size and stream.read(size + 1) == blob)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--review-digest", action="store_true",
                        help="hash one reviewed verify-pair summary from stdin without verifying signatures")
    parser.add_argument("--build-receipts", type=Path, nargs=2, metavar=("X86_64", "AARCH64"),
                        help="compare the two native build receipts during offline review")
    parser.add_argument("root", type=Path, nargs="?")
    parser.add_argument("revision")
    args = parser.parse_args()
    if args.review_digest:
        try:
            require(args.root is None)
            print(review_digest(sys.stdin.buffer.read(4097), args.revision, receipts=args.build_receipts))
            return
        except (OSError, ValueError, RecursionError):
            if args.build_receipts is not None:
                parser.exit(1, "Expected the reviewed pair summary and matching native build receipts.\n")
            parser.exit(1, "Expected one complete verify-pair summary for the reviewed revision.\n")
    if args.build_receipts is not None:
        parser.error("--build-receipts requires --review-digest")
    if args.root is None:
        parser.error("archive root required")
    try:
        reviewed_checkout(args.revision)
        report = check(args.root, args.revision, run=candidate_run())
        reviewed_checkout(args.revision)
        sys.stdout.write(pair_line(report))
    except (OSError, EOFError, ValueError, KeyError, RecursionError, tarfile.TarError, subprocess.SubprocessError):
        parser.exit(1, "Signed candidate verification failed\n")


if __name__ == "__main__":
    main()
