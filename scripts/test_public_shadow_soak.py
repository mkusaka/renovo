from contextlib import redirect_stderr, redirect_stdout
import io
import os
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

import public_shadow_soak as soak


@unittest.skipUnless(sys.platform == "linux", "Linux soak semantics")
class PublicShadowSoak(unittest.TestCase):
    def setUp(self):
        self.approval = dict(cases=16, sha256=soak.PUBLIC_SHADOW_PIN)
        self.inventory = self.enterContext(patch.object(soak, "inventory", return_value=(self.approval, [b"pin"] * 16)))
        self.enterContext(patch.object(soak, "executable", return_value=(Path("plan"), "digest", "version")))
        self.verify = self.enterContext(patch.object(soak, "verify_executable"))
        self.enterContext(patch.object(soak, "corpus", side_effect=lambda _: iter([(b"input", b"{}")] * 16)))
        self.enterContext(patch.object(soak, "bind", return_value=b"pin"))
        self.audit = self.enterContext(patch.object(soak, "audit_with_digest"))
        self.good = dict(differences=0, warnings=0, over_budget=False, peak_rss_kib=100, median_ms=2)
        self.audit.return_value = self.good, "first"
        self.enterContext(patch.object(soak, "launch_control", return_value=99))
        self.parent = self.enterContext(patch.object(soak, "parent_memory", return_value=(2000, 2500)))
        self.children = self.enterContext(patch.object(soak.os, "waitid", side_effect=ChildProcessError))
        self.descriptors = self.enterContext(patch.object(soak, "descriptor_count", return_value=4))
        self.sleep = self.enterContext(patch.object(soak.time, "sleep"))

    def measure(self):
        return soak.soak(Path("corpus"), Path("binary"), 2, 1)

    def test_repeat_revalidates_binary_corpus_and_outputs(self):
        report = self.measure()
        self.assertEqual((report["passes"], report["cases"], report["descriptor_delta"]), (2, 32, 0))
        self.assertEqual(report["case_median_ms"], dict(min=2, median=2, max=2))
        self.assertEqual(self.audit.call_count, 32)
        self.assertEqual(self.verify.call_count, 5)
        self.assertEqual(self.inventory.call_count, 6)
        self.assertEqual(self.sleep.call_count, 3)
        self.assertEqual(self.children.call_count, 4)
        self.assertEqual(report["remaining_direct_children"], 0)
        self.assertEqual(report["parent_peak_rss_kib"], 2500)
        self.assertIsNone(report["max_parent_rss_kib"])

    def test_exact_digest_drift_fails_even_when_normalized_output_passes(self):
        self.audit.side_effect = [(self.good, "first")] * 16 + [(self.good, "second")] * 16
        with self.assertRaises(ValueError):
            self.measure()

    def test_final_pacing_interval_cannot_hide_binary_or_corpus_drift(self):
        approved = (self.approval, [b"pin"] * 16)
        self.inventory.side_effect = [approved] * 5 + [(self.approval, [b"changed"] * 16)]
        with self.assertRaises(ValueError):
            self.measure()
        self.assertEqual(self.audit.call_count, 32)
        self.inventory.side_effect = None
        self.verify.side_effect = [None] * 4 + [ValueError("executable changed")]
        with self.assertRaises(ValueError):
            self.measure()

    def test_descriptor_drift_fails(self):
        self.descriptors.side_effect = [4, 5]
        with self.assertRaises(ValueError):
            self.measure()
        self.assertEqual(self.audit.call_count, 16)

    def test_wrong_approval_stops_before_replay(self):
        self.inventory.return_value = dict(cases=16, sha256="wrong"), [b"pin"] * 16
        with self.assertRaises(ValueError):
            self.measure()
        self.audit.assert_not_called()

    def test_parent_high_water_exceeding_budget_stops_pass_even_if_sampled_rss_is_low(self):
        self.parent.side_effect = [(2000, 2500), (2001, 3001)]
        with self.assertRaises(ValueError):
            soak.soak(Path("corpus"), Path("binary"), 2, 1, max_parent_rss_kib=3000)
        self.assertEqual(self.audit.call_count, 16)

    def test_existing_parent_footprint_can_reject_before_first_case(self):
        with self.assertRaises(ValueError):
            soak.soak(Path("corpus"), Path("binary"), 2, 1, max_parent_rss_kib=2499)
        self.audit.assert_not_called()
        report = soak.soak(Path("corpus"), Path("binary"), 1, 1, max_parent_rss_kib=2500)
        self.assertEqual(report["max_parent_rss_kib"], 2500)

    def test_leaked_direct_child_at_pass_boundary_stops_next_pass(self):
        self.children.side_effect = [ChildProcessError, None]
        with self.assertRaisesRegex(ValueError, "remaining direct child"):
            self.measure()
        self.assertEqual(self.audit.call_count, 16)

    def test_longer_soak_remains_bounded_in_pass_count(self):
        for value in (0, soak.MAX_PASSES + 1, True):
            with self.subTest(value=value), self.assertRaises(ValueError):
                soak.soak(Path("corpus"), Path("binary"), value, 1)
        self.audit.assert_not_called()
        report = soak.soak(Path("corpus"), Path("binary"), 61, 1)
        self.assertEqual((report["passes"], report["cases"]), (61, 976))
        self.assertEqual(report["remaining_direct_children"], 0)

    @unittest.skipUnless(sys.platform == "linux", "Linux CLI")
    def test_cli_redacts_execution_error(self):
        out, err = io.StringIO(), io.StringIO()
        with patch.object(sys, "argv", ["soak", "corpus", "--binary", "binary"]), \
                patch.object(soak, "soak", side_effect=OSError("/private/path")), \
                redirect_stdout(out), redirect_stderr(err), self.assertRaises(SystemExit) as error:
            soak.main()
        self.assertEqual((error.exception.code, out.getvalue(), err.getvalue()),
                         (1, "", "Public shadow soak failed.\n"))



@unittest.skipUnless(sys.platform == "linux", "Linux child observation")
class DirectChildObservation(unittest.TestCase):
    def test_live_and_exited_children_are_detected_without_reaping(self):
        soak.require_no_children()
        with subprocess.Popen([sys.executable, "-B", "-c", "import time; time.sleep(60)"]) as child:
            try:
                with self.assertRaisesRegex(ValueError, "remaining direct child"):
                    soak.require_no_children()
            finally:
                child.terminate()
                child.wait(timeout=5)
        soak.require_no_children()
        with subprocess.Popen([sys.executable, "-B", "-c", "raise SystemExit(17)"]) as child:
            # Observe exit without consuming the child's status.
            exited = os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOWAIT)
            self.assertEqual(exited.si_status, 17)
            with self.assertRaisesRegex(ValueError, "remaining direct child"):
                soak.require_no_children()
            self.assertEqual(child.wait(timeout=5), 17)
        soak.require_no_children()

    def test_linux_parent_reports_positive_resident_and_peak(self):
        rss, high_water = soak.parent_memory()
        self.assertGreater(rss, 0)
        self.assertGreater(high_water, 0)
