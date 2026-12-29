"""Smoke-test benchmark protocol and validation without installing upstream."""

import json
import sys
import unittest

import group_benchmark as bench


@unittest.skipUnless(sys.platform == "linux", "benchmark requires Linux procfs")
class BenchmarkTest(unittest.TestCase):
    def setUp(self):
        capture = bench.load((bench.FIXTURE.parent / "groups.reference.json").read_bytes())
        self.expected = bench.normalize(capture, reference=True)
        self.reply = json.dumps({"groups": capture["groups"], "warnings": []})

    def run_fixture(self, reply):
        program = (
            "import sys\n"
            "print('ready', flush=True)\n"
            "while sys.stdin.buffer.read(1):\n"
            f"    print({reply!r}, flush=True)\n"
        )
        return bench.measure([sys.executable, "-B", "-c", program], None, 2, self.expected)

    def test_startup_first_and_repeated_separate(self):
        result = self.run_fixture(self.reply)
        self.assertEqual(len(result["repeated"]), 2)
        for sample in [result["startup"], result["first"], *result["repeated"]]:
            self.assertGreater(sample["wall_ns"], 0)
            self.assertGreater(sample["peak_rss_kib"], 0)

    def test_budget_is_inclusive_and_covers_startup(self):
        fixture = self.run_fixture(self.reply)
        peak = max(row["peak_rss_kib"] for row in fixture["repeated"]) + 1000
        fixture["startup"]["peak_rss_kib"] = peak
        upstream = {**fixture, "startup": {"wall_ns": 1, "peak_rss_kib": peak * 2}}
        report = {"renovo": fixture, "renovate": upstream, "runs": 2}
        result = bench.compact(report, peak)
        self.assertTrue(result["within_budget"])
        self.assertEqual(result["requests_per_worker"], 3)
        self.assertEqual(result["renovate"]["peak_rss_kib"], peak * 2)
        self.assertFalse(bench.compact(report, peak - 1)["within_budget"])
        with self.assertRaises(ValueError):
            bench.compact({**report, "runs": 3}, peak)

    def test_divergence_aborts_benchmark(self):
        with self.assertRaises(ValueError):
            self.run_fixture('{"groups":[],"warnings":[]}')


if __name__ == "__main__":
    unittest.main()
