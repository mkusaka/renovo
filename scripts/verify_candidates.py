"""Verify both signed previews from a reviewed, clean source checkout."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory

from verify_preview import MACHINES, require, verify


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
    require(re.fullmatch("(?:[0-9a-f]{40}|[0-9a-f]{64})", revision) and revision.strip("0"))
    results = {}
    with TemporaryDirectory() as directory:
        # Verify the same private copy that will be inspected. No artifact code runs.
        private = Path(directory) / "renovo.tar.gz"
        for arch in MACHINES:
            source = root / ("renovo-linux-" + arch)
            archive = source / private.name
            manifest = source / "SHA256SUMS"
            require(not source.is_symlink() and source.is_dir())
            for file, limit in ((archive, 64 << 20), (manifest, 256)):
                require(not file.is_symlink() and file.is_file() and 0 < file.stat().st_size <= limit)
            data = archive.read_bytes()
            private.write_bytes(data)
            authenticate(private, revision)
            with tarfile.open(fileobj=io.BytesIO(data), mode="r|gz") as tar:
                first = tar.next()
                require(first and first.name == "renovo" and first.isreg() and 0 < first.size <= 64 << 20)
                binary = tar.extractfile(first).read()
            verify(data, manifest.read_bytes(), binary, (), arch)
            results[arch] = hashlib.sha256(data).hexdigest()
    return {"revision": revision, "sha256": results}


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
