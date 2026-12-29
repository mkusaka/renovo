"""Activate a verified Linux CLI in a private operator-owned directory."""
import argparse
import fcntl
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import re
import secrets
import stat
import subprocess
import tarfile

from verify_candidates import check
from verify_preview import require


def fingerprint(file):
    with file.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def installed(path):
    info = path.lstat()
    require(stat.S_ISREG(info.st_mode) and info.st_uid == os.geteuid()
            and info.st_nlink == 1 and stat.S_IMODE(info.st_mode) == 0o500)
    require(fingerprint(path) == path.name)


def current(root):
    link = root / "current"
    if not link.is_symlink():
        require(not link.exists())
        return "empty"
    name = os.readlink(link)
    require(re.fullmatch("[a-f0-9]{64}", name))
    installed(root / name)
    return name


def switch(root, expected, binary):
    """Call with authenticated bytes and a trusted parent. No artifact executes."""
    require(0 < len(binary) <= 64 << 20)
    key = hashlib.sha256(binary).hexdigest()
    fd = os.open(root, os.O_DIRECTORY | os.O_NOFOLLOW | os.O_RDONLY)
    try:
        info = os.fstat(fd)
        require(info.st_uid == os.geteuid() and stat.S_IMODE(info.st_mode) == 0o700)
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        directory = Path("/proc/self/fd") / str(fd)
        previous = current(directory)
        require(previous == expected)
        target = directory / key
        if not target.exists():
            temp = directory / ("staging-" + secrets.token_hex(16))
            with temp.open("xb") as output:
                try:
                    os.fchmod(output.fileno(), 0o500)
                    output.write(binary)
                    output.flush()
                    os.fsync(output.fileno())
                    os.link(temp, target)
                finally:
                    temp.unlink()
            os.fsync(fd)
        installed(target)
        if key != previous:
            pending = directory / ("pending-" + secrets.token_hex(16))
            pending.symlink_to(key)
            try:
                os.replace(pending, directory / "current")
                os.fsync(fd)
            finally:
                pending.unlink(missing_ok=True)
        return {"previous": previous, "current": key}
    finally:
        os.close(fd)


def activate(archives, revision, directory, expected, approved):
    require(platform.system() == "Linux")
    arch = platform.machine()
    def git(*args):
        return subprocess.run(["git", *args], check=True, capture_output=True,
                              timeout=15).stdout.strip()
    require(git("rev-parse", "HEAD") == revision.encode())
    require(not git("status", "--porcelain", "--untracked-files=all"))
    report = check(archives, revision)
    require(report["sha256"][arch] == approved)
    with (archives / ("renovo-linux-" + arch) / "renovo.tar.gz").open("rb") as source:
        data = source.read((64 << 20) + 1)
    require(len(data) <= 64 << 20 and hashlib.sha256(data).hexdigest() == approved)
    with tarfile.open(fileobj=io.BytesIO(data), mode="r|gz") as archive:
        entry = archive.next()
        require(entry and entry.name == "renovo" and entry.isreg() and 0 < entry.size <= 64 << 20)
        binary = archive.extractfile(entry).read()
        require(len(binary) == entry.size)
    return switch(directory, expected, binary)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archives", type=Path)
    parser.add_argument("revision")
    parser.add_argument("directory", type=Path)
    parser.add_argument("--expected-binary", required=True)
    parser.add_argument("--approved-archive", required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(activate(args.archives, args.revision, args.directory,
                                  args.expected_binary, args.approved_archive)))
    except (OSError, EOFError, ValueError, KeyError, tarfile.TarError, subprocess.SubprocessError):
        parser.exit(1, "Activation unconfirmed. Inspect current before retrying.\n")
