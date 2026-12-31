"""Rehearse recovery of one verified local preview without modifying its source."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory

from activate import run_probe
from compare import load, normalize, require
from public_performance import executable, verify_executable
from rehearse_public_restart import package_receipt
from shadow import OUTPUT_LIMIT
from verify_candidates import copy_archive, input_directory, member, require_pin


PACKAGER = Path(__file__).resolve().with_name("package.py")
ARCHIVE = "renovo.tar.gz"
MANIFEST = "SHA256SUMS"
INTERRUPTED_EXIT = 72
# Inject a process exit in a disposable output, after the actual first
# replacement. The production CLI does not expose this test hook.
INTERRUPT_AFTER_ARCHIVE_REPLACE = f"""
import os
from pathlib import Path
import runpy
import sys
from unittest.mock import patch

replace = Path.replace

def stop(source, destination):
    result = replace(source, destination)
    if source.name == "{ARCHIVE}":
        os._exit({INTERRUPTED_EXIT})
    return result

sys.argv = sys.argv[1:]
with patch.object(Path, "replace", stop):
    runpy.run_path(sys.argv[0], run_name="__main__")
raise AssertionError("archive replacement was not reached")
"""


def approved_copy(source, destination, approved):
    destination.mkdir(mode=0o700)
    with input_directory(source) as fd, member(fd, ARCHIVE, 64 << 20) as (archive, size), \
            member(fd, MANIFEST, 128) as (manifest, length):
        require(copy_archive(archive, size, destination / ARCHIVE) == approved)
        raw = manifest.read(length + 1)
        require(len(raw) == length and raw == f"{approved}  {ARCHIVE}\n".encode())
        (destination / MANIFEST).write_bytes(raw)
    return raw


def recover_command(output, staging, approved):
    return subprocess.run(
        [sys.executable, "-I", "-B", str(PACKAGER), "--out", str(output),
         "--recover-previous", staging, "--approved-previous", approved],
        env={}, capture_output=True, timeout=90,
    )


def verified_plan(binary, snapshot):
    return run_probe([str(binary), "plan"], input=snapshot, env={},
                     timeout=15, output_limit=OUTPUT_LIMIT)


def rehearse(binary, distribution, approved, scratch):
    require(sys.platform == "linux")
    require_pin(approved)
    target, digest, version = executable(binary)
    before = package_receipt(distribution, target, digest)
    require(before["archive_sha256"] == approved)
    with Path("fixtures/mixed.json").open("rb") as stream:
        snapshot = stream.read((16 << 20) + 1)
    require(0 < len(snapshot) <= 16 << 20)
    baseline = verified_plan(target, snapshot)
    _, warnings = normalize(load(baseline), reference=False, require_checked_files=True)
    require(not warnings)
    with TemporaryDirectory(dir=scratch) as work:
        root = Path(work)
        output = root / "dist"
        manifest = approved_copy(distribution, output, approved)
        require(package_receipt(output, target, digest) == before)

        # The second input is intentionally inert. The interruption must
        # preserve the trusted old package; the replacement is never run.
        substitute = root / "inert-candidate"
        substitute.write_bytes(b"interrupted packaging rehearsal")
        stopped = subprocess.run(
            [sys.executable, "-I", "-B", "-c", INTERRUPT_AFTER_ARCHIVE_REPLACE,
             str(PACKAGER), "--binary", str(substitute), "--out", str(output)],
            env={}, capture_output=True, timeout=90,
        )
        require((stopped.returncode, stopped.stdout, stopped.stderr) ==
                (INTERRUPTED_EXIT, b"", b""))
        require((output / MANIFEST).read_bytes() == manifest)
        with (output / ARCHIVE).open("rb") as stream:
            require(hashlib.file_digest(stream, "sha256").hexdigest() != approved)
        saved, = output.glob("*/previous.tar.gz")
        with saved.open("rb") as stream:
            require(hashlib.file_digest(stream, "sha256").hexdigest() == approved)

        denied = recover_command(output, saved.parent.name, "0" * 64)
        require((denied.returncode, denied.stdout, denied.stderr) == (
            1, b"", b"Preview recovery unconfirmed. Inspect the output pair before retrying.\n"))
        with saved.open("rb") as stream:
            require(hashlib.file_digest(stream, "sha256").hexdigest() == approved)
        require((output / MANIFEST).read_bytes() == manifest)
        with (output / ARCHIVE).open("rb") as stream:
            require(hashlib.file_digest(stream, "sha256").hexdigest() != approved)

        restored = recover_command(output, saved.parent.name, approved)
        require(restored.returncode == 0 and not restored.stderr)
        require(json.loads(restored.stdout) == dict(schema=1, archive_sha256=approved, restored=True))
        require(not saved.exists())
        require(package_receipt(output, target, digest) == before)
        retried = recover_command(output, saved.parent.name, approved)
        require(retried.returncode == 0 and not retried.stderr)
        require(json.loads(retried.stdout) == dict(schema=1, archive_sha256=approved, restored=False))
        require(package_receipt(output, target, digest) == before)

        # The archive has already been verified against the local binary.
        # Extract only its checked executable to a fixed private name.
        extracted = root / "renovo"
        with tarfile.open(output / ARCHIVE, "r:gz") as archive:
            header = archive.next()
            require(header and header.name == "renovo" and header.isreg() and 0 < header.size <= 64 << 20)
            with archive.extractfile(header) as stream:
                require(copy_archive(stream, header.size, extracted) == digest)
        extracted.chmod(0o500)
        require(verified_plan(extracted, snapshot) == baseline)
    require(package_receipt(distribution, target, digest) == before)
    verify_executable(target, version)
    return dict(schema=1, archive_sha256=approved, binary_sha256=digest,
                sbom_sha256=before["sbom_sha256"], interrupted_exit=INTERRUPTED_EXIT,
                wrong_pin_refused=True, restored=True, retry_renamed=False,
                mixed_report_sha256=hashlib.sha256(baseline).hexdigest(),
                source_unchanged=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--dist", type=Path, required=True)
    parser.add_argument("--approved-archive", required=True)
    parser.add_argument("--scratch", type=Path, default=Path.cwd())
    args = parser.parse_args()
    try:
        report = rehearse(args.binary, args.dist, args.approved_archive, args.scratch)
    except (OSError, EOFError, KeyError, TypeError, ValueError, RuntimeError,
            subprocess.SubprocessError, tarfile.TarError):
        parser.exit(1, "Local preview recovery rehearsal failed.\n")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
