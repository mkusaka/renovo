import hashlib
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

import burst_trend


class BurstTrend(unittest.TestCase):
    def setUp(self):
        self.audit = self.enterContext(patch.object(burst_trend, "audited"))
        fixtures = self.enterContext(patch.object(burst_trend, "ownership"))
        fixtures.side_effect = lambda profile: (profile.encode(), 1, 1)
        build = self.enterContext(patch.object(burst_trend, "executable"))
        build.side_effect = lambda path: (path, str(path), "version")
        self.verify = self.enterContext(patch.object(burst_trend, "verify_executable"))
        self.batch = self.enterContext(patch.object(burst_trend, "concurrent_batch"))
        self.audit.side_effect = lambda binary, data, *_: (data, hashlib.sha256(data).digest())
        self.batch.return_value = dict(sum_child_peaks_kib=40, slowest_ms=2)

    def measure(self, rounds=2):
        return burst_trend.measure(Path("old"), Path("new"), rounds)

    def test_alternates_order_and_preserves_mixed_and_burst_input_binding(self):
        result = self.measure()
        self.assertEqual([str(call.args[0]) for call in self.batch.call_args_list],
                         ["old", "new", "new", "old"] * 2)
        mixed = self.batch.call_args_list[0].args[1]
        self.assertEqual(len(set(mixed)), 4)
        for index, call in enumerate(self.batch.call_args_list):
            self.assertEqual(call.args[1], mixed if index < 4 else mixed[:1] * 4)
        self.assertEqual(self.verify.call_count, 8)
        self.assertEqual(result["results"]["pnpm_age_burst"]["candidate"]["slowest_ms"],
                         dict(min=2, median=2, max=2))

    def test_rejects_changed_input_or_report_before_contention(self):
        for changed in ("input", "report"):
            def audit(binary, data, *_):
                digest = hashlib.sha256(data).digest()
                if binary == Path("new"):
                    return (data + b"changed", digest) if changed == "input" else (data, b"other digest")
                return data, digest
            self.audit.side_effect = audit
            with self.subTest(changed=changed), self.assertRaisesRegex(ValueError, "build reports differ"):
                self.measure()
            self.batch.assert_not_called()

    def test_child_report_drift_aborts_the_comparison(self):
        self.batch.side_effect = ValueError("concurrent report drift")
        with self.assertRaisesRegex(ValueError, "concurrent report drift"):
            self.measure()
        self.batch.assert_called_once()
        self.verify.assert_not_called()

    def test_api_rejects_invalid_rounds_before_audit(self):
        for rounds in (0, -1, 11, True, 1.5):
            with self.subTest(rounds=rounds), self.assertRaisesRegex(ValueError, "invalid round count"):
                self.measure(rounds)
        self.audit.assert_not_called()

    def test_cli_rejects_out_of_range_rounds(self):
        for rounds in ("0", "11"):
            result = subprocess.run([sys.executable, "-B", burst_trend.__file__, "old", "new", "--rounds", rounds],
                                    capture_output=True, text=True, timeout=10)
            self.assertEqual(result.returncode, 2)
            self.assertFalse(result.stdout)
            self.assertIn("invalid choice", result.stderr)

    @unittest.skipUnless(sys.platform == "linux", "Linux benchmark")
    def test_cli_redacts_missing_build_path(self):
        result = subprocess.run(
            [sys.executable, "-B", burst_trend.__file__, "/private/missing-baseline", "missing", "--rounds", "1"],
            capture_output=True, text=True, timeout=10,
        )
        self.assertEqual((result.returncode, result.stdout, result.stderr),
                         (1, "", "Workspace burst comparison failed.\n"))
