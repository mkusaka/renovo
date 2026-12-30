#!/usr/bin/env python3
"""Relay one synthetic lookup between two offline rootless Podman containers."""
from contextlib import contextmanager
import os
import re
import secrets
import select
import struct
import subprocess
import sys
import time

PODMAN = "/usr/bin/podman"
REQUEST = b"RENOVO/1 RELEASES\n"
REPLIES = {"npm": b'["1.2.3"]', "bundler": b'["3.4.5"]'}
HEADER = struct.Struct(">QQQ")  # Network, PID and mount namespace inodes.


class Rejected(Exception):
    """A fixed diagnostic, never a tool message or response body."""


def command(image, name, role, manager):
    if not re.fullmatch(r"sha256:[a-f0-9]{64}", image):
        raise Rejected("local image ID")
    if role not in ("split-reader", "split-broker", "split-tls") or manager not in REPLIES:
        raise Rejected("worker profile")
    return [
        PODMAN, "run", "--rm", "--interactive", "--pull=never", "--name", name,
        "--network=none", "--no-hosts", "--http-proxy=false", "--image-volume=ignore",
        "--read-only", "--read-only-tmpfs=false",
        "--tmpfs=/tmp:rw,nosuid,nodev,noexec,size=32m,mode=1777",
        "--workdir=/tmp", "--env=HOME=/tmp", "--user=65534:65534", "--cap-drop=all",
        "--security-opt=no-new-privileges", "--ipc=private", "--pid=private",
        "--uts=private", "--cgroupns=private", "--cgroups=enabled", "--cpus=1",
        "--pids-limit=64", "--memory=256m", "--memory-swap=256m", "--timeout=60",
        "--log-driver=none", "--sdnotify=ignore", "--entrypoint=/probe", image, role,
        *([manager] if role != "split-reader" else []),
    ]


def runtime_env():
    env = {"PATH": "/usr/bin:/bin"}
    for key in ("HOME", "XDG_RUNTIME_DIR"):
        if key in os.environ:
            env[key] = os.environ[key]
    return env


def check_runtime():
    # Ask only for the two policy fields. Never retain or print a full
    # machine report, which may include local identities and paths.
    template = "{{.Host.Security.Rootless}} {{.Host.CgroupsVersion}}"
    deadline = time.monotonic() + 10
    with subprocess.Popen([PODMAN, "info", "--format", template], cwd="/", env=runtime_env(),
                          stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, bufsize=0,
                          stderr=subprocess.DEVNULL, close_fds=True) as child:
        try:
            expected = b"true v2\n"
            if receive(child.stdout, len(expected), deadline) != expected:
                raise Rejected("rootless cgroup v2 runtime")
            receive(child.stdout, 1, deadline, eof=True)
            if child.wait(timeout=remaining(deadline)):
                raise Rejected("runtime status")
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=5)


@contextmanager
def container(image, role, manager):
    name = "renovo-split-" + secrets.token_hex(16)
    env = runtime_env()
    with subprocess.Popen(command(image, name, role, manager), cwd="/", env=env,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0,
                          stderr=subprocess.DEVNULL, close_fds=True) as child:
        try:
            yield child
        finally:
            if child.poll() is None:
                child.kill()
                child.wait(timeout=5)
            if child.returncode:
                # Include the cleanup target explicitly. Never prune by prefix.
                subprocess.run([PODMAN, "rm", "--force", "--ignore", name], env=env,
                               stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                               stderr=subprocess.DEVNULL, cwd="/", timeout=5, check=True)


def remaining(deadline):
    budget = deadline - time.monotonic()
    if budget <= 0:
        raise Rejected("deadline")
    return budget


def receive(stream, length, deadline, *, eof=False):
    data = bytearray()
    while len(data) < length:
        if not select.select([stream], [], [], remaining(deadline))[0]:
            raise Rejected("deadline")
        chunk = os.read(stream.fileno(), length - len(data))
        if not chunk:
            if eof and not data:
                return b""
            raise Rejected("short frame")
        data.extend(chunk)
    if eof:
        raise Rejected("trailing output")
    return bytes(data)


def reply(sender, payload, expected, deadline):
    if sender.stdin.write(payload) != len(payload):
        raise Rejected("short write")
    sender.stdin.close()
    result = receive(sender.stdout, len(expected), deadline)
    if result != expected:
        raise Rejected("unexpected response")
    receive(sender.stdout, 1, deadline, eof=True)
    if sender.wait(timeout=remaining(deadline)):
        raise Rejected("child status")
    return result


def launcher_namespaces():
    # Read only the launcher. The child inodes come from each live probe.
    try:
        return tuple(os.stat("/proc/self/ns/" + ns).st_ino for ns in ("net", "pid", "mnt"))
    except OSError:
        raise Rejected("launcher namespaces") from None


def exchange(reader, broker, manager, deadline):
    # Both roles must be live at once. No credential or grant crosses
    # either container's standard streams.
    headers = [HEADER.unpack(receive(c.stdout, HEADER.size, deadline))
               for c in (reader, broker)]
    if any(not a or not b or not host or a == b or host in (a, b)
           for a, b, host in zip(*headers, launcher_namespaces(), strict=True)):
        raise Rejected("namespace separation")
    request = receive(reader.stdout, len(REQUEST), deadline)
    if request != REQUEST:
        raise Rejected("worker request")
    response = reply(broker, request, REPLIES[manager], deadline)
    reply(reader, response, REPLIES[manager], deadline)


def main(args):
    if args not in ([], ["--tls-broker"]):
        raise Rejected("invalid arguments")
    if os.geteuid() == 0 or not sys.platform.startswith("linux"):
        raise Rejected("rootless Linux required")
    image = os.environ.get("RENOVO_PAIRED_IMAGE", "")
    if not re.fullmatch(r"sha256:[a-f0-9]{64}", image):
        raise Rejected("local image ID")
    broker_image, role = image, "split-broker"
    if args:
        broker_image = os.environ.get("RENOVO_TLS_IMAGE", "")
        if image == broker_image or not re.fullmatch(r"sha256:[a-f0-9]{64}", broker_image):
            raise Rejected("separate local broker image")
        role = "split-tls"
    check_runtime()
    for manager in REPLIES:
        deadline = time.monotonic() + 45
        with container(image, "split-reader", manager) as reader, \
                container(broker_image, role, manager) as broker:
            exchange(reader, broker, manager, deadline)
    label = "loopback TLS" if args else "metadata"
    print(f"PASS split {label} channels, 2 jobs, 4 networkless containers")


if __name__ == "__main__":
    try:
        main(sys.argv[1:])
    except Rejected as error:
        sys.exit(f"Split metadata probe failed during {error}")
    except (OSError, subprocess.SubprocessError):
        sys.exit("Split metadata probe failed during process supervision")
