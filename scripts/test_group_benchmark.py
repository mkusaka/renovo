"""Smoke-test benchmark protocol and validation without installing upstream."""

import json
import os
import time
from types import SimpleNamespace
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

    def test_dense_snapshot_preserves_block_and_partitions(self):
        original = bench.load((bench.FIXTURE.parent / "groups.reference.json").read_bytes())
        data, reference = bench.expanded(bench.FIXTURE.read_bytes(), original)
        snapshot = bench.load(data)
        deps = bench.load(snapshot["files"]["package.json"].encode())["dependencies"]
        self.assertEqual(len(deps), 257)
        self.assertEqual({"npm:" + name for name in deps}, set(snapshot["releases"]))
        for group in reference["groups"]:
            prefix = "alpha-" if group["name"] == "all packages" else "beta-"
            names = {update["dep"]["name"] for update in group["updates"]}
            self.assertEqual(len(names), 128)
            self.assertEqual(names, {name for name in deps if name.startswith(prefix)})
        self.assertIn("blocked", deps)
        bench.normalize(reference, reference=True)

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

    def test_relative_peak_budget_uses_exact_values(self):
        def worker(peak):
            row = {"wall_ns": 1, "peak_rss_kib": peak, "rss_kib": peak}
            return dict(startup=row, first=row, repeated=[row], median_repeated_wall_ns=1)
        report = dict(renovo=worker(250000), renovate=worker(1000000), runs=1)
        self.assertTrue(bench.compact(report, 250000, 25)["within_budget"])
        self.assertFalse(bench.compact(report, 249999, 25)["within_budget"])
        report["renovo"] = worker(250001)
        result = bench.compact(report, 300000, 25)
        self.assertEqual(result["peak_percent_of_upstream"], 25.0)
        self.assertFalse(result["within_budget"])
        report["renovate"] = worker(0)
        with self.assertRaises(ValueError):
            bench.compact(report, 300000, 25)

    def test_partial_reply_cannot_outlive_deadline_or_merge_two_frames(self):
        for payload in (b"partial", b"first\nsecond\n", b"ok\n"):
            read_fd, write_fd = os.pipe()
            with os.fdopen(read_fd, "rb") as reader, os.fdopen(write_fd, "wb", buffering=0) as writer:
                writer.write(payload)
                worker = SimpleNamespace(pid=os.getpid(), stdout=reader)
                if payload == b"ok\n":
                    line, _ = bench.receive(worker, time.perf_counter_ns(), timeout=1)
                    self.assertEqual(line, b"ok")
                else:
                    with self.assertRaises(ValueError):
                        bench.receive(worker, time.perf_counter_ns(), timeout=0.05)

    def test_divergence_aborts_benchmark(self):
        with self.assertRaises(ValueError):
            self.run_fixture('{"groups":[],"warnings":[]}')


if __name__ == "__main__":
    unittest.main()
