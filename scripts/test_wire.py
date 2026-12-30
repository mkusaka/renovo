"""The provider verifier must reject oversized or stalled peer responses."""
from pathlib import Path
import sys
import tempfile
import unittest

from wire import check_provider, exchange


@unittest.skipUnless(sys.platform == "linux", "POSIX process group controls")
class Wire(unittest.TestCase):
    def run_peer(self, statement, timeout=5):
        with tempfile.TemporaryDirectory() as root:
            peer = Path(root) / "fixture"
            peer.write_text("#!/usr/bin/python3\nimport os, sys, time\n"
                            "assert sys.stdin.buffer.read() == b'frame'\n" + statement)
            peer.chmod(0o700)
            return exchange(peer, root, b"frame", timeout)

    def test_both_streams_bounded_independently(self):
        result = self.run_peer("os.write(2, b'e'*65536)\nos.write(1, b'a'*65536)")
        self.assertEqual(result.returncode, 0)
        self.assertEqual(result.stdout, b"a" * 65536)
        self.assertEqual(result.stderr, b"e" * 65536)
        for fd in (1, 2):
            with self.assertRaises(ValueError):
                self.run_peer(f"os.write({fd}, b'a'*65537)")

    def test_timeout_after_partial_response_and_stalled_descendant(self):
        with self.assertRaises(ValueError):
            self.run_peer("os.write(1, b'{')\nif os.fork() == 0: time.sleep(30)", timeout=0.25)

    def test_audit_drains_early_diagnostics_while_sending_large_snapshots(self):
        with tempfile.TemporaryDirectory() as root:
            client = Path(root) / "fixture"
            client.write_text("""#!/usr/bin/python3 -IS
import os, sys
assert sys.argv[1:] == ["check-provider", "peer"]
os.write(2, b"d" * 65536)
assert sys.stdin.buffer.read() == b"x" * (1 << 20)
os.write(1, b"accepted")
""")
            client.chmod(0o700)
            result = check_provider(client, "peer", root, b"x" * (1 << 20), timeout=5)
            self.assertEqual(result.returncode, 0)
            self.assertEqual(result.stdout, b"accepted")
            self.assertEqual(result.stderr, b"d" * 65536)
            for command, expected, timeout in [
                ("", "timed out", 0.5),
                ("os.write(2, b'd' * 65537)", "invalid comparison input", 5),
            ]:
                client.write_text("#!/usr/bin/python3 -IS\nimport os, time\n"
                                  + command + "\ntime.sleep(20)\n")
                with self.assertRaisesRegex(ValueError, expected):
                    check_provider(client, "peer", root, b"x" * (1 << 20), timeout=timeout)
