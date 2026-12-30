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
