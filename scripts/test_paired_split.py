"""Offline protocol and cleanup controls. No Podman or network calls."""
from contextlib import contextmanager
import os
from pathlib import Path
import runpy
import subprocess
import sys
import time
from types import SimpleNamespace
import unittest
from unittest.mock import patch

RUN = runpy.run_path(str(Path(__file__).with_name("paired_split.py")))
IMAGE = "sha256:" + "a" * 64
REJECTED = RUN["Rejected"]

# Stand-ins for the outer stdio protocol only. The hosted job runs the
# actual CLI over separate Unix sockets inside the offline containers.
ACTOR = r"""
import struct, sys
role, manager, case = sys.argv[1:]
out = sys.stdout.buffer
namespaces = [1, 2, 3] if role == "reader" else [4, 5, 6]
if role == "broker" and case in ("net", "pid", "mount"):
    i = ["net", "pid", "mount"].index(case)
    namespaces[i] = i + 1
out.write(struct.pack(">QQQ", *namespaces))
request = b"RENOVO/1 RELEASES\n"
response = b'["1.2.3"]' if manager == "npm" else b'["3.4.5"]'
if role == "reader":
    out.write(request if case != "invalid" else b"X" * len(request))
out.flush()
data = sys.stdin.buffer.read()
if role == "broker":
    if data != request:
        sys.exit(2)
    if case == "short":
        sys.exit(0)
    if case == "wrong":
        response = b'["9.9.9"]'
elif data != response:
    sys.exit(3)
out.write(response)
if role == "broker" and case == "extra":
    out.write(b"synthetic-marker")
if case == role:
    sys.exit(4)
"""


@contextmanager
def actor(role, manager, case):
    with subprocess.Popen([sys.executable, "-IB", "-c", ACTOR, role, manager, case],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0,
                          stderr=subprocess.DEVNULL, env={}) as process:
        try:
            yield process
        finally:
            if process.poll() is None:
                process.kill()


@unittest.skipUnless(sys.platform.startswith("linux"), "Linux split reader")
class SplitChannels(unittest.TestCase):
    def replay(self, case, manager="npm"):
        with actor("reader", manager, case) as reader, actor("broker", manager, case) as broker:
            RUN["exchange"](reader, broker, manager, time.monotonic() + 10)

    def test_both_protocol_profiles(self):
        for manager in ("npm", "bundler"):
            self.replay("ok", manager)

    def test_either_role_sharing_the_launcher_stops_before_the_request(self):
        exchange = RUN["exchange"]
        host = RUN["launcher_namespaces"]()
        for role in range(2):
            for field in range(3):
                ids = [[number + offset for number in host] for offset in (1, 2)]
                ids[role][field] = host[field]
                headers = [RUN["HEADER"].pack(*row) for row in ids]
                endpoint = SimpleNamespace(stdout=object())
                with self.subTest(role=role, field=field), \
                        patch.dict(exchange.__globals__, receive=lambda *_: headers.pop(0)), \
                        self.assertRaisesRegex(REJECTED, "^namespace separation$"):
                    exchange(endpoint, endpoint, "npm", time.monotonic() + 5)
                self.assertEqual(headers, [])

    def test_unreadable_launcher_identity_fails_closed(self):
        with patch.object(os, "stat", side_effect=OSError("synthetic-marker")), \
                self.assertRaisesRegex(REJECTED, "^launcher namespaces$"):
            RUN["launcher_namespaces"]()

    def test_separation_and_exact_response_required(self):
        for case in ("net", "pid", "mount", "invalid", "short", "wrong", "extra",
                     "reader", "broker"):
            with self.subTest(case=case), self.assertRaises(REJECTED) as refusal:
                self.replay(case)
            self.assertNotIn("synthetic-marker", str(refusal.exception))

    def test_no_shared_or_remote_profile(self):
        command = RUN["command"]
        for role in ("split-reader", "split-broker", "split-tls"):
            args = command(IMAGE, "probe", role, "npm")
            for required in ("--network=none", "--pid=private", "--pull=never", "--read-only",
                             "--cap-drop=all", "--security-opt=no-new-privileges",
                             "--http-proxy=false", "--log-driver=none", "--timeout=60",
                             "--memory=256m", "--memory-swap=256m", "--pids-limit=64",
                             "--cpus=1", "--cgroups=enabled", "--cgroupns=private",
                             "--entrypoint=/probe"):
                self.assertEqual(args.count(required), 1)
            self.assertNotIn("--privileged", args)
            self.assertEqual("npm" in args, role != "split-reader")
        for image in ("", "latest", "example.invalid/other", IMAGE + "\n"):
            with self.assertRaises(REJECTED):
                command(image, "probe", "split-reader", "npm")

    def test_tls_requires_a_different_local_broker_image(self):
        with patch.object(os, "geteuid", return_value=1000), \
                patch.dict(os.environ, {"RENOVO_PAIRED_IMAGE": IMAGE}), \
                patch.object(subprocess, "Popen") as launch:
            for image in ("", IMAGE, "example.invalid/broker"):
                os.environ["RENOVO_TLS_IMAGE"] = image
                with self.assertRaises(REJECTED):
                    RUN["main"](["--tls-broker"])
            with self.assertRaises(REJECTED):
                RUN["main"](["--network=host"])
            launch.assert_not_called()

    def test_failed_launch_does_not_retry_with_host_network(self):
        with patch.object(subprocess, "Popen", side_effect=OSError) as launch, \
                patch.dict(os.environ, {"NPM_TOKEN": "synthetic-marker"}):
            with self.assertRaises(OSError), RUN["container"](IMAGE, "split-reader", "npm"):
                self.fail("unexpected launch")
            self.assertEqual(launch.call_count, 1)
            self.assertNotIn("NPM_TOKEN", launch.call_args.kwargs["env"])

    def test_rootless_v2_observation_before_launch(self):
        for response, status in [(b"true v2\n", 0), (b"false v2\n", 0), (b"true v1\n", 0),
                                 (b"true v2\n", 1), (b"true v2\nextra", 0), (b"true", 0)]:
            with self.subTest(response=response, status=status), \
                    patch.object(subprocess, "Popen") as launch, \
                    patch.object(os, "geteuid", return_value=1000), \
                    patch.dict(os.environ, {"RENOVO_PAIRED_IMAGE": IMAGE}):
                reader, writer = os.pipe()
                with os.fdopen(reader, "rb", buffering=0) as stream:
                    os.write(writer, response)
                    os.close(writer)
                    child = launch.return_value.__enter__.return_value
                    child.stdout = stream
                    child.wait.return_value = status
                    if response == b"true v2\n" and not status:
                        RUN["check_runtime"]()
                    else:
                        with self.assertRaises(REJECTED):
                            RUN["main"]([])
                self.assertEqual(launch.call_count, 1)
                self.assertEqual(launch.call_args.args[0][1:3], ["info", "--format"])

    def test_deadline_and_bounded_cleanup(self):
        with self.assertRaises(REJECTED):
            RUN["remaining"](time.monotonic() - 1)
        with patch.object(subprocess, "Popen") as launch, patch.object(subprocess, "run") as remove:
            child = launch.return_value.__enter__.return_value
            child.poll.return_value = None
            child.returncode = -9
            with RUN["container"](IMAGE, "split-reader", "npm"):
                pass
            child.kill.assert_called_once()
            child.wait.assert_called_once_with(timeout=5)
            args = launch.call_args.args[0]
            name = args[args.index("--name") + 1]
            self.assertRegex(name, r"^renovo-split-[a-f0-9]{32}$")
            self.assertEqual(remove.call_args.args[0],
                             [RUN["PODMAN"], "rm", "--force", "--ignore", name])
            self.assertEqual(remove.call_args.kwargs["timeout"], 5)


if __name__ == "__main__":
    unittest.main()
