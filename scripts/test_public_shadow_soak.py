from contextlib import redirect_stderr, redirect_stdout
import io
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

import public_shadow_soak as soak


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
        self.enterContext(patch.object(soak, "parent_rss", return_value=2000))
        self.descriptors = self.enterContext(patch.object(soak, "descriptor_count", return_value=4))
        self.sleep = self.enterContext(patch.object(soak.time, "sleep"))

    def measure(self):
        return soak.soak(Path("corpus"), Path("binary"), 2, 1)

    def test_repeat_revalidates_binary_corpus_and_outputs(self):
        report = self.measure()
        self.assertEqual((report["passes"], report["cases"], report["descriptor_delta"]), (2, 32, 0))
        self.assertEqual(report["case_median_ms"], dict(min=2, median=2, max=2))
        self.assertEqual(self.audit.call_count, 32)
        self.assertEqual(self.verify.call_count, 4)
        self.assertEqual(self.inventory.call_count, 5)
        self.assertEqual(self.sleep.call_count, 3)

    def test_exact_digest_drift_fails_even_when_normalized_output_passes(self):
        self.audit.side_effect = [(self.good, "first")] * 16 + [(self.good, "second")] * 16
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

    @unittest.skipUnless(sys.platform == "linux", "Linux CLI")
    def test_cli_redacts_execution_error(self):
        out, err = io.StringIO(), io.StringIO()
        with patch.object(sys, "argv", ["soak", "corpus", "--binary", "binary"]), \
                patch.object(soak, "soak", side_effect=OSError("/private/path")), \
                redirect_stdout(out), redirect_stderr(err), self.assertRaises(SystemExit) as error:
            soak.main()
        self.assertEqual((error.exception.code, out.getvalue(), err.getvalue()),
                         (1, "", "Public shadow soak failed.\n"))
