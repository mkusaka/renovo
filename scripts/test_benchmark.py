import os
import sys
import unittest
from benchmark import wait_for_plan


@unittest.skipUnless(sys.platform == "linux", "Linux accounting")
class Accounting(unittest.TestCase):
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
