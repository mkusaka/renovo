import os
import sys
import unittest
from benchmark import benchmark, wait_for_plan


@unittest.skipUnless(sys.platform == "linux", "Linux accounting")
class Accounting(unittest.TestCase):
    def test_report_schema_requires_an_integer(self):
        for data in (b'{"schema":true}', b'{"schema":1.0}', b'{"schema":"1"}', b'{}'):
            with self.subTest(data=data), self.assertRaisesRegex(ValueError, "unexpected report"):
                benchmark("/bin/cat", data, 1, command="-")

    def test_capture_drains_large_reports_and_preserves_accounting(self):
        data = b'{"schema":1}' + b" " * (256 << 10)
        regular = benchmark("/bin/cat", data, 1, command="-")
        bounded = benchmark("/bin/cat", data, 1, command="-", output_limit=len(data))
        self.assertEqual(regular["report_sha256"], bounded["report_sha256"])
        for sample in (bounded["first"], *bounded["repeated"]):
            self.assertGreaterEqual(sample["child_max_rss_kib"], 0)
            self.assertGreaterEqual(sample["child_cpu_seconds"], 0)
        with self.assertRaisesRegex(ValueError, "output exceeds limit"):
            benchmark("/bin/cat", data, 1, command="-", output_limit=128)

    def test_bounded_repeats_stream_exact_bytes_and_keep_the_first_schema_check(self):
        import hashlib
        import json
        from unittest.mock import patch
        from benchmark import run_plan
        import tempfile

        data = b'{"schema":1}' + b" " * (1 << 20)
        with patch("json.loads", wraps=json.loads) as loads:
            result = benchmark("/bin/cat", data, 3, command="-", output_limit=len(data))
            self.assertEqual(loads.call_count, 1)
        self.assertEqual(result["report_sha256"], hashlib.sha256(data).hexdigest())
        with tempfile.TemporaryFile() as snapshot:
            snapshot.write(data)
            with self.assertRaisesRegex(ValueError, "output exceeds limit"):
                run_plan("/bin/cat", snapshot, "-", output_limit=len(data)-1, digest_only=True)
            with self.assertRaisesRegex(ValueError, "requires an output limit"):
                run_plan("/bin/cat", snapshot, "-", digest_only=True)
        with self.assertRaisesRegex(ValueError, "unexpected report"):
            benchmark("/bin/cat", b"{}", 1, command="-", output_limit=32)

    def test_capture_deadline_reaps_child_with_open_stdout(self):
        reader, writer = os.pipe()
        try:
            pid = os.posix_spawn("/bin/sleep", ["sleep", "30"], {},
                                 file_actions=[(os.POSIX_SPAWN_DUP2, writer, 1)])
            os.close(writer)
            with self.assertRaisesRegex(ValueError, "deadline"):
                wait_for_plan(pid, 0.01, capture=(reader, bytearray(), 16))
            with self.assertRaises(ChildProcessError):
                os.waitpid(pid, os.WNOHANG)
        finally:
            os.close(reader)

    def test_deadline_reaps_child(self):
        pid = os.posix_spawn("/bin/sleep", ["sleep", "30"], {})
        with self.assertRaisesRegex(ValueError, "deadline"):
            wait_for_plan(pid, 0.01)
        with self.assertRaises(ChildProcessError):
            os.waitpid(pid, os.WNOHANG)

    def test_success_keeps_per_process_accounting(self):
        pid = os.posix_spawn("/bin/true", ["true"], {})
        child, status, usage = wait_for_plan(pid)
        self.assertEqual((child, status), (pid, 0))
        self.assertGreaterEqual(usage.ru_maxrss, 0)
