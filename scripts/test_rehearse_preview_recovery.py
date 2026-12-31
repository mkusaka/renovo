"""Exercise the complete recovery driver against an inert checked package."""
from contextlib import redirect_stderr, redirect_stdout
import hashlib
import io
from pathlib import Path
import platform
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from package import package
import rehearse_preview_recovery as rehearsal
from verify_preview import MACHINES


@unittest.skipUnless(sys.platform == "linux" and platform.machine() in MACHINES,
                     "Linux native preview layout")
class PreviewRecovery(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.binary = self.root / "inert"
        machine = MACHINES[platform.machine()]
        self.binary.write_bytes(b"\x7fELF\x02\x01\x01" + bytes(9) + b"\x03\x00"
                                + machine.to_bytes(2, "little") + b"fixture")
        self.distribution = self.root / "trusted-preview"
        self.scratch = self.root / "scratch"
        self.scratch.mkdir()
        package(self.binary, self.distribution)
        self.original = {p.name: p.read_bytes() for p in self.distribution.iterdir()}
        self.approved = hashlib.sha256(self.original["renovo.tar.gz"]).hexdigest()
        self.enterContext(patch("rehearse_public_restart.build_prefixes", return_value=set()))
        self.report = b'{"schema":1,"groups":[],"warnings":[]}'

    def rehearsal(self, approved=None):
        return rehearsal.rehearse(self.binary, self.distribution,
                                   self.approved if approved is None else approved, self.scratch)

    def assert_original_intact(self):
        self.assertEqual({p.name: p.read_bytes() for p in self.distribution.iterdir()}, self.original)
        self.assertFalse(list(self.scratch.iterdir()))

    def test_child_interruption_recovery_and_retry_use_private_copies(self):
        # The package and replacement processes are real. The inert
        # executable's plan output is substituted, so it never runs.
        with patch.object(rehearsal, "verified_plan", return_value=self.report) as plan:
            report = self.rehearsal()
        self.assertEqual(plan.call_count, 2)
        self.assertEqual(plan.call_args_list[0].args[0], self.binary)
        self.assertNotEqual(plan.call_args_list[1].args[0], self.binary)
        self.assertEqual(report["archive_sha256"], self.approved)
        self.assertEqual(report["binary_sha256"], hashlib.sha256(self.binary.read_bytes()).hexdigest())
        self.assertEqual(report["mixed_report_sha256"], hashlib.sha256(self.report).hexdigest())
        self.assertEqual(report["interrupted_exit"], rehearsal.INTERRUPTED_EXIT)
        self.assertTrue(report["wrong_pin_refused"] and report["restored"] and report["source_unchanged"])
        self.assertFalse(report["retry_renamed"])
        self.assert_original_intact()

    def test_wrong_approval_rejects_before_planning(self):
        wrong = "1" * 64 if self.approved != "1" * 64 else "2" * 64
        with patch.object(rehearsal, "verified_plan") as plan, self.assertRaises(ValueError):
            self.rehearsal(wrong)
        plan.assert_not_called()
        self.assert_original_intact()

    def test_extracted_output_drift_never_returns_a_success_report(self):
        with patch.object(rehearsal, "verified_plan", side_effect=[self.report, b"changed"]), \
                self.assertRaises(ValueError):
            self.rehearsal()
        self.assert_original_intact()

    def test_cli_redacts_source_details_on_failure(self):
        stdout, stderr = io.StringIO(), io.StringIO()
        with patch("sys.argv", ["rehearse_preview_recovery.py", "--binary", str(self.binary),
                                "--dist", str(self.distribution), "--approved-archive", self.approved]), \
                patch.object(rehearsal, "rehearse", side_effect=OSError("private path")), \
                redirect_stdout(stdout), redirect_stderr(stderr), self.assertRaises(SystemExit) as exc:
            rehearsal.main()
        self.assertEqual((exc.exception.code, stdout.getvalue(), stderr.getvalue()),
                         (1, "", "Local preview recovery rehearsal failed.\n"))
