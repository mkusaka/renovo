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

from verify_preview import MACHINES, check_contents, require


REPOSITORY = "mkusaka/renovo"


def authenticate(file, revision):
    subprocess.run([
        "gh", "attestation", "verify", str(file), "--repo", REPOSITORY,
        "--signer-workflow", REPOSITORY + "/.github/workflows/candidate.yml",
        "--source-digest", revision, "--source-ref", "refs/heads/main",
        "--predicate-type", "https://slsa.dev/provenance/v1",
        "--deny-self-hosted-runners",
    ], stdin=subprocess.DEVNULL, capture_output=True, timeout=90, check=True)


def check(root, revision):
    with check_pair(root, revision) as (report, _, _):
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
def check_pair(root, revision):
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
        for private in copies.values():
            authenticate(private, revision)
        # Finish both external commands before reading either archive.
        # Reject substitutions during the other architecture's check too.
        for arch, private in copies.items():
            with input_directory(private.parent) as directory:
                with member(directory, private.name, 64 << 20) as (stream, _):
                    require(hashlib.file_digest(stream, "sha256").hexdigest() == results[arch])
                    stream.seek(0)
                    binaries[arch] = check_contents(stream, results[arch], manifests[arch], arch, None)
        yield {"revision": revision, "sha256": results}, binaries, copies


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
    parser.add_argument("root", type=Path)
    parser.add_argument("revision")
    args = parser.parse_args()
    try:
        reviewed_checkout(args.revision)
        report = check(args.root, args.revision)
        reviewed_checkout(args.revision)
        print(json.dumps(report, sort_keys=True))
    except (OSError, EOFError, ValueError, KeyError, tarfile.TarError, subprocess.SubprocessError):
        parser.exit(1, "Signed candidate verification failed\n")


if __name__ == "__main__":
    main()
