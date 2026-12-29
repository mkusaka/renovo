"""Offline checks for paired SCM measurement output and workload generation."""
import io
import unittest
from unittest.mock import patch

import scm_benchmark as benchmark


class ScmBenchmarkTests(unittest.TestCase):
    def test_same_workload_with_different_page_sizes(self):
        for size, expected in ((50, 20), (1000, 1)):
            stream = io.BytesIO()
            benchmark.write_input(stream, size)
            payload = stream.getvalue()
            self.assertEqual(payload.count(b'"body":'), 1000)
            self.assertEqual(payload.count(b'],['), expected - 1)
            self.assertLess(len(payload), 16 * 1024 * 1024)

    def test_order_rotates_and_warmup_is_excluded(self):
        warmup = ("same", 100, 120, 0.05)
        first = ("same", 10, 20, 0.01)
        second = ("same", 30, 40, 0.02)
        with patch.object(benchmark, "write_input"), patch.object(
            benchmark, "run", side_effect=[warmup, warmup, second, first, first, second]
        ) as run:
            summary = benchmark.compare(["before", "after"], 50, 2)
        order = [args[0][0] for args in run.call_args_list]
        self.assertEqual(order, ["before", "after", "after", "before", "before", "after"])
        self.assertEqual([row["peak_rss_kib"] for row in summary["results"]], [10, 30])

    def test_refuses_changed_decision_bytes(self):
        with patch.object(benchmark, "write_input"), patch.object(
            benchmark, "run", side_effect=[("one", 10, 20, 0.01), ("two", 10, 20, 0.01)]
        ), self.assertRaises(ValueError):
            benchmark.compare(["before", "after"], 50, 2)
