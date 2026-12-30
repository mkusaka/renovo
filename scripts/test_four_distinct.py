"""Verify independent workload and output binding in the Linux sampler."""
import hashlib
import sys
import unittest
from unittest.mock import patch

from scale_gate import MemoryBudgetExceeded, concurrent_batch, concurrent_plans


def distinct_cases():
    inputs = (b"first\n", b"second input\n", b"third\0input", b"fourth input" * 1024)
    return [(data, hashlib.sha256(data).hexdigest()) for data in inputs]


class FourDistinct(unittest.TestCase):
    @unittest.skipUnless(sys.platform == "linux", "Linux child usage")
    def test_four_real_outputs_are_bound_in_input_order(self):
        cases = distinct_cases()
        result = concurrent_batch("/bin/cat", cases, 1 << 30, command="-")
        self.assertEqual(result["concurrent_plans"], 4)
        self.assertEqual(len(result["child_peaks_kib"]), 4)
        self.assertTrue(all(peak > 0 for peak in result["child_peaks_kib"]))
        self.assertEqual(result["sum_child_peaks_kib"], sum(result["child_peaks_kib"]))

        shifted = [(data, cases[(index + 1) % len(cases)][1])
                   for index, (data, _) in enumerate(cases)]
        with self.assertRaisesRegex(ValueError, "concurrent report drift"):
            concurrent_batch("/bin/cat", shifted, 1 << 30, command="-")

    @unittest.skipUnless(sys.platform == "linux", "Linux child usage")
    def test_four_real_children_obey_combined_cap(self):
        with self.assertRaisesRegex(MemoryBudgetExceeded, "combined peak memory budget exceeded"):
            concurrent_batch("/bin/cat", distinct_cases(), 1 << 30, command="-", max_total_kib=3)

    def test_batch_rejects_non_four_input_counts(self):
        cases = distinct_cases()
        with patch("scale_gate.subprocess.run") as run:
            for invalid in (cases[:3], cases + cases[:1]):
                with self.subTest(count=len(invalid)), self.assertRaises(ValueError):
                    concurrent_batch("/bin/cat", invalid, 1 << 30)
            run.assert_not_called()

    def test_legacy_wrapper_passes_two_copies_in_original_order(self):
        cases = distinct_cases()[:2]
        with patch("scale_gate.concurrent_batch", return_value={"concurrent_plans": 4}) as batch:
            report = concurrent_plans("/bin/cat", cases, 5, command="-", max_total_kib=10, output_limit=100)
        self.assertEqual(report, {"concurrent_plans": 4})
        batch.assert_called_once_with("/bin/cat", cases * 2, 5, command="-", max_total_kib=10, output_limit=100)
