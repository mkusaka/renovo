"""Verify both signed previews from a reviewed, clean source checkout."""
import argparse
from contextlib import ExitStack, contextmanager
import hashlib
import json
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


def copy_archive(source, target):
    digest = hashlib.sha256()
    size = source.stat().st_size
    require(0 < size <= 64 << 20)
    with source.open("rb") as stream, target.open("xb") as out:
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
        for arch in MACHINES:
            private = Path(stack.enter_context(TemporaryDirectory())) / "renovo.tar.gz"
            source = root / ("renovo-linux-" + arch)
            archive = source / private.name
            manifest = source / "SHA256SUMS"
            require(not source.is_symlink() and source.is_dir())
            for file, limit in ((archive, 64 << 20), (manifest, 256)):
                require(not file.is_symlink() and file.is_file() and 0 < file.stat().st_size <= limit)
            results[arch] = copy_archive(archive, private)
            authenticate(private, revision)
            with private.open("rb") as stream, manifest.open("rb") as checksums:
                require(hashlib.file_digest(stream, "sha256").hexdigest() == results[arch])
                stream.seek(0)
                binaries[arch] = check_contents(stream, results[arch], checksums.read(257), arch, None)
            copies[arch] = private
        yield {"revision": revision, "sha256": results}, binaries, copies


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("revision")
    args = parser.parse_args()
    try:
        def git(*command):
            return subprocess.run(["git", *command], capture_output=True,
                                  timeout=15, check=True).stdout.strip()
        require(git("rev-parse", "HEAD") == args.revision.encode())
        require(not git("status", "--porcelain", "--untracked-files=all"))
        print(json.dumps(check(args.root, args.revision), sort_keys=True))
    except (OSError, EOFError, ValueError, KeyError, tarfile.TarError, subprocess.SubprocessError):
        parser.exit(1, "Signed candidate verification failed\n")


if __name__ == "__main__":
    main()
