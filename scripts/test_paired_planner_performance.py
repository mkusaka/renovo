"""Independent checks for paired accounting and nonextrapolating integration."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from parallel_memory import MAX_SAMPLE_GAP_NS, integrate_sweep
from paired_planner_performance import balanced_separated_order, summarize, summarize_area


class Accounting(unittest.TestCase):
    def test_integration_stops_at_missing_child_and_does_not_fill_gaps(self):
        prev, rss, pss, duration, gap = integrate_sweep({}, [(1, 1000, 200, 100), (2, 1000, 400, 200)])
        self.assertEqual((rss, pss, duration, gap), (0, 0, 0, 0))
        prev, rss, pss, duration, gap = integrate_sweep(prev, [(1, 2000, 300, 150)])
        self.assertEqual((rss, pss, duration, gap), (500000, 250000, 1000, 1000))
        _, rss, pss, duration, gap = integrate_sweep(prev, [(1, 4000, 500, 250), (2, 4000, 600, 300)])
        self.assertEqual((rss, pss, duration, gap), (1600000, 800000, 2000, 2000))
        with self.assertRaises(ValueError):
            integrate_sweep(prev, [(1, 1000, 100, 90)])

    def test_integral_never_extrapolates_across_large_scheduling_gaps(self):
        prev, *_ = integrate_sweep({}, [(1, 1, 200, 100)])
        later = MAX_SAMPLE_GAP_NS + 2
        prev, rss, pss, duration, gap = integrate_sweep(prev, [(1, later, 400, 200)])
        self.assertEqual((rss, pss, duration, gap), (0, 0, 0, MAX_SAMPLE_GAP_NS + 1))
        _, rss, pss, duration, gap = integrate_sweep(prev, [(1, later + 2, 600, 300)])
        self.assertEqual((rss, pss, duration, gap), (2000, 1000, 2, 2))

    @unittest.skipUnless(sys.platform == "linux", "Linux wait4")
    def test_profile_launcher_reports_exact_digest_cpu_and_block_ops(self):
        data = b"controlled payload"
        with tempfile.TemporaryFile() as file:
            file.write(data)
            file.flush()
            result = subprocess.run(
                [sys.executable, "-I", "-S", "-B", str(Path(__file__).with_name("benchmark.py")),
                 "--profile-usage", "/bin/cat", "-", "1024", str(file.fileno())],
                pass_fds=(file.fileno(),), env={}, capture_output=True, check=True, timeout=15,
            )
        self.assertEqual(result.stderr, b"")
        report = json.loads(result.stdout)
        row, = report["rows"]
        self.assertEqual(row["report_sha256"], hashlib.sha256(data).hexdigest())
        self.assertEqual(row["report_bytes"], len(data))
        self.assertEqual(row["wall_ns"], report["batch_wall_ns"])
        self.assertGreater(row["wall_ns"], 0)
        self.assertGreaterEqual(row["child_cpu_seconds"], 0)
        self.assertAlmostEqual(row["child_cpu_seconds"], row["child_user_seconds"] + row["child_system_seconds"])
        self.assertGreaterEqual(row["child_input_blocks"], 0)
        self.assertGreaterEqual(row["child_output_blocks"], 0)

    def test_separated_focus_balances_both_independent_orderings(self):
        orders = [balanced_separated_order(i) for i in range(12)]
        self.assertEqual(len(set(orders)), 4)
        self.assertTrue(all(orders.count(value) == 3 for value in set(orders)))

    def test_batch_throughput_uses_overlap_span_not_sum_of_child_latencies(self):
        row = dict(wall_ns=100_000_000, child_max_rss_kib=10, child_cpu_seconds=0.03,
                   child_user_seconds=0.02, child_system_seconds=0.01,
                   child_input_blocks=2, child_output_blocks=1, report_bytes=20)
        raw = dict(rows=[row] * 4, batch_wall_ns=200_000_000,
                   noop_child_peak_rss_kib=4, input_bytes=100, updates=16)
        result = summarize([raw])
        self.assertEqual(result["plans_per_second"], 20)
        self.assertEqual(result["updates_per_second"], 80)
        self.assertEqual(result["latency_p95_ms"], 100)
        self.assertEqual(result["max_sum_individual_peaks_kib"], 40)
        self.assertEqual(result["block_input_operations"], 8)
        self.assertAlmostEqual(result["user_seconds"], 0.08)
        self.assertAlmostEqual(result["system_seconds"], 0.04)

    def test_area_reports_only_observed_child_seconds_and_requires_a_sample_interval(self):
        row = dict(by_active_count={"4": dict(complete_sweeps=3, sampled_peak_sum_rss_kib=10,
                                              sampled_peak_sum_pss_kib=8)},
                   valid_child_samples=12, observed_child_ns=2_000_000_000,
                   max_sample_gap_ns=10_000_000, sampled_rss_gib_seconds=0.25,
                   sampled_pss_gib_seconds=0.125)
        result = summarize_area([row])
        self.assertEqual(result["observed_child_seconds"], 2)
        self.assertEqual(result["sampled_mean_child_pss_kib"], 65536)
        self.assertEqual(result["max_sample_gap_ms"], 10)
        with self.assertRaises(ValueError):
            summarize_area([dict(row, observed_child_ns=0)])
