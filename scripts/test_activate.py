import fcntl
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from activate import approved_policy, current, run_probe, switch


class Activation(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.first = switch(self.root, "empty", b"first")["current"]

    def test_reversible(self):
        second = switch(self.root, self.first, b"second")
        self.assertEqual(second["previous"], self.first)
        with self.assertRaises(ValueError):
            switch(self.root, self.first, b"third")
        self.assertEqual((self.root / "current").read_bytes(), b"second")
        self.assertEqual(switch(self.root, second["current"], b"first")["current"], self.first)
        self.assertEqual(switch(self.root, self.first, b"first")["previous"], self.first)

    def test_cannot_replace_unknown_or_linked_files(self):
        key = hashlib.sha256(b"second").hexdigest()
        (self.root / key).symlink_to(self.first)
        with self.assertRaises(ValueError):
            switch(self.root, self.first, b"second")
        self.assertEqual(current(self.root), self.first)
        (self.root / self.first).chmod(0o700)
        with self.assertRaises(ValueError):
            switch(self.root, self.first, b"third")

    def test_exclusive_and_private(self):
        fd = os.open(self.root, os.O_DIRECTORY)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX)
            with self.assertRaises(BlockingIOError):
                switch(self.root, self.first, b"second")
        finally:
            os.close(fd)
        self.root.chmod(0o750)
        with self.assertRaises(ValueError):
            switch(self.root, self.first, b"second")

    def test_interrupted_change(self):
        with patch("activate.os.replace", side_effect=OSError):
            with self.assertRaises(OSError):
                switch(self.root, self.first, b"second")
        self.assertEqual(current(self.root), self.first)
        self.assertFalse(list(self.root.glob("pending-*")))
        self.assertEqual(switch(self.root, self.first, b"second")["previous"], self.first)

    def test_both_attestations_before_activation_and_replay(self):
        from activate import activate
        from test_verify_candidates import Pair

        pair = Pair("test_pair_checks_each_claim_and_machine")
        pair.setUp()
        self.addCleanup(pair.doCleanups)
        archive = pair.root / "renovo-linux-x86_64" / "renovo.tar.gz"
        approved = hashlib.sha256(archive.read_bytes()).hexdigest()

        def git(argv, **kwargs):
            data = pair.revision.encode() if argv[1] == "rev-parse" else b""
            return subprocess.CompletedProcess(argv, 0, stdout=data)

        with patch("activate.platform.machine", return_value="x86_64"), \
             patch("activate.subprocess.run", side_effect=git), \
             patch("verify_candidates.authenticate") as authenticate:
            args = (pair.root, pair.revision, self.root, self.first, approved)
            with patch("activate.validate_deployment") as probe:
                policy = (b"synthetic-policy", 1, 1001)
                authenticate.side_effect = [None, ValueError()]
                with self.assertRaises(ValueError):
                    activate(*args, policy=policy)
                self.assertEqual(current(self.root), self.first)
                authenticate.side_effect = None
                with self.assertRaises(ValueError):
                    activate(*args[:-1], "0"*64, policy=policy)
                self.assertEqual(current(self.root), self.first)
                changed = activate(*args)
                probe.assert_not_called()
            self.assertNotEqual(changed["current"], self.first)
            self.assertEqual(current(self.root), changed["current"])
            with self.assertRaises(ValueError):
                activate(*args)

    def test_sandbox_policy_is_bounded_pinned_and_service_owned(self):
        def checked(data):
            return approved_policy(io.BytesIO(data), hashlib.sha256(data).hexdigest())

        data = json.dumps({"schema": 1, "service_uid": 1001,
                           "runtime": {"managers": {"npm": {}, "cargo": {}}}}).encode()
        with patch("activate.service_uid", return_value=1001):
            self.assertEqual(checked(data), (data, 2, 1001))
            with self.assertRaises(ValueError):
                approved_policy(io.BytesIO(data + b"\n"), hashlib.sha256(data).hexdigest())
            for invalid in [data + b" " * 65536, data.replace(b"1001", b"2002"),
                            data.replace(b'"npm"', b'"cargo"'), b"{}"]:
                with self.assertRaises(ValueError):
                    checked(invalid)
        with patch("activate.os.getuid", return_value=0), patch("activate.os.geteuid", return_value=0):
            with self.assertRaises(ValueError):
                checked(data.replace(b"1001", b"0"))

    @patch("activate.service_uid", return_value=1001)
    def test_authenticated_candidate_is_checked_before_switch(self, _service):
        policy = (b"synthetic-policy", 2, 1001)
        output = b'{"schema":1,"offline":true,"profiles_checked":2}'
        selected = hashlib.sha256(b"candidate").hexdigest()

        def probe(argv, **options):
            self.assertEqual(current(self.root), self.first)
            self.assertEqual(argv, [str(self.root.resolve() / selected), "sandbox-check", "--policy"])
            self.assertEqual(options["env"], {"PATH": "/usr/bin:/bin", "HOME": "/",
                                              "XDG_RUNTIME_DIR": "/"})
            self.assertEqual(options["input"], policy[0])
            self.assertEqual(options["timeout"], 1900)
            return output

        with patch.dict(os.environ, {"HOME": "/", "XDG_RUNTIME_DIR": "/",
                                    "TOKEN": "synthetic"}, clear=True), \
                patch("activate.run_probe", side_effect=probe) as run:
            with self.assertRaises(ValueError):
                switch(self.root, "empty", b"candidate", policy=policy)
            run.assert_not_called()
            result = switch(self.root, self.first, b"candidate", policy=policy)
            self.assertEqual(result["current"], selected)
            run.assert_called_once()

    @patch("activate.service_uid", return_value=1001)
    def test_failed_or_partial_probe_preserves_the_active_binary(self, _service):
        policy = (b"synthetic-policy", 1, 1001)
        valid = b'{"schema":1,"offline":true,"profiles_checked":1}'
        failures = [subprocess.TimeoutExpired("probe", 1), subprocess.CalledProcessError(1, "probe")]
        for reply in [b"", b"{}", b"x" * 257, valid.replace(b"true", b"1"),
                      valid.replace(b":1}", b":true}"), valid.replace(b":1}", b":2}"),
                      valid.replace(b":1}", b':2,"profiles_checked":1}'),
                      valid.replace(b":1}", b':1,"unexpected":"synthetic"}')]:
            failures.append(reply)
        with patch.dict(os.environ, {}, clear=True):
            for failure in failures:
                with patch("activate.run_probe", side_effect=[failure]), \
                        self.assertRaises((ValueError, subprocess.SubprocessError)):
                    switch(self.root, self.first, b"candidate", policy=policy)
                self.assertEqual(current(self.root), self.first)
                self.assertFalse(list(self.root.glob("pending-*")))

    @patch("activate.service_uid", return_value=1001)
    def test_candidate_rechecked_after_probe(self, _service):
        def changed(argv, **options):
            Path(argv[0]).chmod(0o700)
            return b'{"schema":1,"offline":true,"profiles_checked":1}'

        with patch.dict(os.environ, {}, clear=True), \
                patch("activate.run_probe", side_effect=changed), self.assertRaises(ValueError):
            switch(self.root, self.first, b"candidate", policy=(b"synthetic-policy", 1, 1001))
        self.assertEqual(current(self.root), self.first)

    def test_probe_bounds_and_session(self):
        import sys
        def execute(script):
            return run_probe([sys.executable, "-I", "-c", script],
                             input=b"x" * 65536, env={}, timeout=5)
        self.assertEqual(execute("""import os, sys
assert os.getcwd() == "/" and os.getpid() == os.getsid(0)
assert sys.stdin.buffer.read() == b"x" * 65536
sys.stdout.buffer.write(b"x" * 256)
"""), b"x" * 256)
        for script in ("print('x' * 257)", "import sys; print('error', file=sys.stderr)"):
            with self.assertRaises(ValueError):
                execute("import sys; sys.stdin.buffer.read(); " + script)

    def test_timeout_stops_attached_helper_holding_a_pipe(self):
        import sys
        import time
        marker = self.root / "helper"
        # The leader exits while its helper retains the output pipe.
        # A disposable advisory lock shows when that helper is gone.
        script = """import fcntl, os, sys, time
sys.stdin.buffer.read()
if os.fork() == 0:
    with open(sys.argv[1], 'xb') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        time.sleep(15)
"""
        with self.assertRaises(subprocess.TimeoutExpired):
            run_probe([sys.executable, "-I", "-c", script, str(marker)],
                      input=b"test", env={}, timeout=2)
        with marker.open("rb") as lock:
            until = time.monotonic() + 3
            while True:
                try:
                    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    break
                except BlockingIOError:
                    self.assertLess(time.monotonic(), until)
                    time.sleep(0.02)
