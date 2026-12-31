"""Activate a verified Linux CLI in a private operator-owned directory."""
import argparse
from contextlib import contextmanager
import errno
import fcntl
import gzip
import hashlib
import io
import json
import math
import os
from pathlib import Path
import platform
import re
import secrets
import selectors
import signal
import stat
import subprocess
import sys
import tarfile
import time
import zlib

from verify_candidates import PairApprovalError, check_pair, require_pin, reviewed_checkout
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


def unique_record(items):
    record = dict(items)
    require(len(record) == len(items))
    return record


def finite_number(text):
    # JSON's explicit nonfinite extensions and overflowing exponents reach
    # different decoder hooks. Reject both at every nesting depth.
    value = float(text)
    require(math.isfinite(value))
    return value


def decode_record(data):
    return json.loads(data, object_pairs_hook=unique_record,
                      parse_constant=finite_number, parse_float=finite_number)


def service_uid():
    uid = os.getuid()
    require(uid == os.geteuid() != 0 and os.getgid() == os.getegid())
    return uid


def approved_policy(stream, digest):
    data = stream.read(65537)
    require(0 < len(data) <= 65536 and hashlib.sha256(data).hexdigest() == digest)
    request = decode_record(data)
    require(isinstance(request, dict) and set(request) == {"schema", "service_uid", "runtime"})
    require(type(request["schema"]) is int and request["schema"] == 1)
    uid = request["service_uid"]
    require(type(uid) is int and uid == service_uid())
    runtime = request["runtime"]
    require(isinstance(runtime, dict))
    profiles = runtime["managers"]
    require(isinstance(profiles, dict) and profiles and set(profiles) <= {"npm", "cargo", "bundler"})
    return data, len(profiles), uid


def run_probe(argv, *, input, env, timeout, output_limit=256, before_io=None):
    """Bound the probe and its helpers, optionally checking the child before I/O."""
    require(type(output_limit) is int and output_limit > 0)
    deadline = time.monotonic() + timeout
    child = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                             stderr=subprocess.PIPE, cwd="/", env=env,
                             close_fds=True, start_new_session=True, bufsize=0)
    try:
        if before_io is not None:
            before_io(child)
        output = bytearray()
        pending = memoryview(input)
        with selectors.DefaultSelector() as events:
            events.register(child.stdin, selectors.EVENT_WRITE)
            events.register(child.stdout, selectors.EVENT_READ)
            events.register(child.stderr, selectors.EVENT_READ)
            while events.get_map():
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise subprocess.TimeoutExpired(argv, timeout)
                for key, _ in events.select(remaining):
                    stream = key.fileobj
                    if stream is child.stdin:
                        # Writes no larger than Linux PIPE_BUF after readiness.
                        pending = pending[os.write(key.fd, pending[:4096]):]
                        if pending:
                            continue
                    else:
                        limit = min(65536, output_limit + 1 - len(output)) if stream is child.stdout else 1
                        chunk = os.read(key.fd, limit)
                        if chunk:
                            require(stream is child.stdout and len(output) + len(chunk) <= output_limit)
                            output.extend(chunk)
                            continue
                    events.unregister(stream)
                    stream.close()
        status = child.wait(timeout=max(0, deadline - time.monotonic()))
        if status:
            raise subprocess.CalledProcessError(status, argv)
        return bytes(output)
    except BaseException:
        # No poll or wait has reaped the group leader while helpers hold
        # either pipe. Only target this new session's original process group.
        if child.returncode is None:
            try:
                os.killpg(child.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            child.wait(timeout=5)
        raise
    finally:
        for stream in (child.stdin, child.stdout, child.stderr):
            stream.close()


def validate_deployment(target, policy):
    """Run only the selected, verified executable under the service identity."""
    data, count, uid = policy
    require(uid == service_uid())
    environment = {"PATH": "/usr/bin:/bin"}
    for name in ("HOME", "XDG_RUNTIME_DIR"):
        if name in os.environ:
            require(os.path.isabs(os.environ[name]))
            environment[name] = os.environ[name]
    # Resolve the controller's pinned directory before exec. The lock fd
    # must not be inherited. The service owns the private, stable parent.
    executable = target.resolve(strict=True)
    require(executable.samefile(target))
    installed(executable)
    output = run_probe([str(executable), "sandbox-check", "--policy"],
                       input=data, env=environment, timeout=1900)
    require(0 < len(output) <= 256)
    report = decode_record(output)
    require(isinstance(report, dict) and type(report.get("schema")) is int
            and report.get("offline") is True and type(report.get("profiles_checked")) is int)
    require(report == {"schema": 1, "offline": True, "profiles_checked": count})


def switch(root, expected, binary, *, policy=None, shadow=None):
    """Call with authenticated bytes and a trusted parent. Only an opt-in checks runtime."""
    require(0 < len(binary) <= 64 << 20)
    return switch_stream(root, expected, io.BytesIO(binary), len(binary),
                         hashlib.sha256(binary).hexdigest(), policy=policy, shadow=shadow)


def finish_staging(directory, target, size, fd):
    """Complete the link/unlink step interrupted after installing this digest."""
    info = target.lstat()
    if info.st_nlink == 1:
        return
    require(info.st_nlink == 2 and stat.S_ISREG(info.st_mode) and
            info.st_uid == os.geteuid() and stat.S_IMODE(info.st_mode) == 0o500 and
            info.st_size == size and fingerprint(target) == target.name)
    with os.scandir(directory) as entries:
        for entry in entries:
            if (re.fullmatch(r"staging-[0-9a-f]{32}", entry.name) and
                    os.path.samestat(info, entry.stat(follow_symlinks=False))):
                os.unlink(entry.name, dir_fd=fd)
                os.fsync(fd)
                return
    raise ValueError("Unexpected link to staged executable")


def open_unnamed(fd):
    return os.open(".", os.O_TMPFILE | os.O_WRONLY, mode=0o500, dir_fd=fd)


@contextmanager
def stage_output(directory, fd):
    """Use an unnamed Linux inode until the complete stream has been verified."""
    try:
        raw = open_unnamed(fd)
    except OSError as error:
        if error.errno not in (errno.EOPNOTSUPP, errno.EISDIR, errno.EINVAL):
            raise
        # Preserve activation on filesystems without O_TMPFILE support.
        temp = directory / ("staging-" + secrets.token_hex(16))
        with temp.open("xb") as output:
            try:
                yield output, temp
            finally:
                temp.unlink()
    else:
        with os.fdopen(raw, "wb") as output:
            yield output, None


def switch_stream(root, expected, stream, size, key, *, policy=None, shadow=None, promote=None):
    """Stage the binary only if its verified digest is not already installed."""
    require(0 < size <= 64 << 20 and re.fullmatch("[0-9a-f]{64}", key))
    if promote is not None:
        require(policy is not None and shadow is not None)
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
            with stage_output(directory, fd) as (output, temp):
                os.fchmod(output.fileno(), 0o500)
                digest = hashlib.sha256()
                remaining = size
                while remaining:
                    chunk = stream.read(min(65536, remaining))
                    require(0 < len(chunk) <= remaining)
                    digest.update(chunk)
                    output.write(chunk)
                    remaining -= len(chunk)
                require(not stream.read(1) and digest.hexdigest() == key)
                output.flush()
                os.fsync(output.fileno())
                if temp is None:
                    # dst_dir_fd selects linkat with AT_SYMLINK_FOLLOW for
                    # the proc descriptor. The destination must be absent.
                    os.link(f"/proc/self/fd/{output.fileno()}", key,
                            dst_dir_fd=fd, follow_symlinks=True)
                else:
                    os.link(temp, target)
            os.fsync(fd)
        else:
            finish_staging(directory, target, size, fd)
        installed(target)
        # Probes revalidate the old selection themselves. Plain activation
        # must also detect a change while streaming or recovering a file.
        if policy is None and shadow is None:
            require(current(directory) == previous)
        if policy is not None:
            validate_deployment(target, policy)
            installed(target)
            require(current(directory) == previous)
        if shadow is not None:
            from rollout_shadow import validate
            service_uid()
            measurements = validate(target, shadow)
            installed(target)
            require(current(directory) == previous)
        receipt = {}
        if promote is not None:
            from release_checks import check
            receipt["shadow"] = measurements
            receipt["checks"] = check(promote)
            installed(target)
            require(current(directory) == previous)
        if key != previous:
            # A process can exit between symlink and replacement. Reserve
            # one name per target so repeated attempts bound the leftovers.
            pending = directory / ("pending-" + key)
            created = False
            try:
                pending.symlink_to(key)
                created = True
            except FileExistsError:
                info = pending.lstat()
                require(stat.S_ISLNK(info.st_mode) and info.st_uid == os.geteuid()
                        and info.st_nlink == 1 and os.readlink(pending) == key)
            try:
                os.replace(pending, directory / "current")
            except OSError:
                if created:
                    pending.unlink(missing_ok=True)
                raise
        # A previous invocation may have exited after rename but before
        # syncing the directory. A matching link is not a durable receipt.
        os.fsync(fd)
        # A stable link name can still point to a missing, altered or
        # multiply linked binary. Check the installed bytes on retries too.
        require(current(directory) == key)
        return {"previous": previous, "current": key, **receipt}
    finally:
        os.close(fd)


def activate(archives, revision, directory, expected, approved, *, policy=None, shadow=None, promote_main=False,
             approved_pair=None):
    if promote_main or approved_pair is not None:
        require_pin(approved_pair)
    require(platform.system() == "Linux")
    arch = platform.machine()
    reviewed_checkout(revision)
    evidence = {}
    if promote_main:
        require(policy is not None and shadow is not None)
        # Construct before switching. Bind approvals to the actual policy
        # bytes and omit manager settings, input paths and service identity.
        evidence = {"evidence": {
            "schema": 1, "arch": arch, "archive_sha256": approved,
            "policy_sha256": hashlib.sha256(policy[0]).hexdigest(),
            "shadow_sha256": shadow[3], "max_rss_kib": shadow[1],
            "max_median_ms": shadow[2],
        }}
    with check_pair(archives, revision, approval=approved_pair) as (report, binaries, copies):
        require(report["sha256"][arch] == approved)
        if promote_main:
            # Match the candidate verify-pair summary from the exact private
            # copies, without reopening any operator-supplied artifact path.
            evidence["signed_pair"] = report
        reviewed_checkout(revision)
        with copies[arch].open("rb") as source, gzip.GzipFile(fileobj=source, mode="rb") as gz, \
                tarfile.open(fileobj=gz, mode="r|") as archive:
            entry = archive.next()
            require(entry and entry.name == "renovo" and entry.isreg())
            with archive.extractfile(entry) as stream:
                receipt = switch_stream(directory, expected, stream, entry.size, binaries[arch],
                                        policy=policy, shadow=shadow,
                                        promote=revision if promote_main else None)
                return {**receipt, **evidence}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archives", type=Path)
    parser.add_argument("revision")
    parser.add_argument("directory", type=Path)
    parser.add_argument("--expected-binary", required=True)
    parser.add_argument("--approved-archive", required=True)
    parser.add_argument("--approved-pair", metavar="SHA256",
                        help="pin the approved verify-pair summary, required for main promotion")
    parser.add_argument("--approved-sandbox-policy", metavar="SHA256",
                        help="run the authenticated candidate's sandbox check using pinned stdin")
    parser.add_argument("--shadow-directory", type=Path)
    parser.add_argument("--max-rss-kib", type=int)
    parser.add_argument("--max-median-ms", type=int)
    parser.add_argument("--approved-shadow", metavar="SHA256")
    parser.add_argument("--promote-main", action="store_true",
                        help="require sandbox and shadow evidence and recheck current main before switching")
    args = parser.parse_args()
    try:
        shadow = (args.shadow_directory, args.max_rss_kib, args.max_median_ms, args.approved_shadow)
        if all(value is None for value in shadow):
            shadow = None
        else:
            require(all(value is not None for value in shadow))
        if args.promote_main:
            require(shadow is not None and args.approved_sandbox_policy is not None)
        if args.promote_main or args.approved_pair is not None:
            require_pin(args.approved_pair)
        policy = None
        if args.approved_sandbox_policy is not None:
            policy = approved_policy(sys.stdin.buffer, args.approved_sandbox_policy)
        print(json.dumps(activate(args.archives, args.revision, args.directory,
                                  args.expected_binary, args.approved_archive, policy=policy, shadow=shadow,
                                  promote_main=args.promote_main, approved_pair=args.approved_pair)))
    except PairApprovalError:
        parser.exit(1, "Missing, invalid or unmatched approved pair digest. Activation not started.\n")
    except (OSError, zlib.error, EOFError, ValueError, KeyError, TypeError, OverflowError, RecursionError, tarfile.TarError, subprocess.SubprocessError):
        parser.exit(1, "Activation unconfirmed. Inspect current before retrying.\n")
