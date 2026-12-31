"""Regression checks for the reviewed cache-scope comparison's report gate."""
import copy
from pathlib import Path
import unittest
from unittest.mock import patch

import cache_scope_oracle as oracle


class CacheScopeComparison(unittest.TestCase):
    def test_expected_reports_cover_pinned_and_candidate(self):
        first = oracle.expected(False)
        second = oracle.expected(True)
        self.assertEqual(len(first["helm"]), 12)
        self.assertEqual(sum(row[0] == 2 for row in second["helm"]), 9)
        self.assertEqual(first["isolation"], [1, 2, 3, 4, 1, 2])
        self.assertEqual(oracle.checked_report(first, candidate=False), first)
        self.assertEqual(oracle.checked_report(second, candidate=True), second)

    def test_gate_rejects_lost_private_exclusion(self):
        candidate = oracle.expected(True)
        candidate["helm"][3] = [1, False]
        with self.assertRaises(ValueError):
            oracle.checked_report(candidate, candidate=True)

    def test_gate_rejects_namespace_and_policy_drift(self):
        for section, idx, value in (
            ("isolation", 1, 1),
            ("options", 2, ["terraform-provider", True, True]),
            ("callbacks", 0, True),
            ("helm", 0, [True, True]),
        ):
            with self.subTest(section=section):
                report = copy.deepcopy(oracle.expected(True))
                report[section][idx] = value
                with self.assertRaises(ValueError):
                    oracle.checked_report(report, candidate=True)

    def test_summary_requires_both_pinned_reports(self):
        with patch.object(oracle, "capture", side_effect=[
            oracle.expected(False), oracle.expected(True)
        ]) as capture:
            result = oracle.compare(Path("fixed"), Path("reviewed"))
        self.assertEqual(capture.call_count, 2)
        self.assertEqual(capture.call_args_list[0].kwargs, {"candidate": False})
        self.assertEqual(capture.call_args_list[1].kwargs, {"candidate": True})
        self.assertEqual(result["changed_helm_admission"], 9)
        self.assertEqual(result["changed_explicit_policy_calls"], 6)
        self.assertEqual(result["isolation_controls"], 6)

    def test_capture_stops_before_node_on_failed_source_verification(self):
        with patch.object(oracle, "verify", side_effect=ValueError), \
                patch.object(oracle, "verify_candidate", side_effect=ValueError), \
                patch.object(oracle.subprocess, "run") as run:
            for candidate in (False, True):
                with self.assertRaises(ValueError):
                    oracle.capture(Path("unverified"), candidate=candidate)
            run.assert_not_called()


if __name__ == "__main__":
    unittest.main()
