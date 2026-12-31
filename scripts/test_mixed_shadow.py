"""Exercise the approved input and concurrent report boundaries of mixed shadow replay."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import call, patch

import mixed_shadow
from parallel_memory import NoOverlappingSample
from rollout_shadow import inspect


class MixedShadow(unittest.TestCase):
    def setUp(self):
        work = TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.directory = Path(work.name) / "pairs"
        self.directory.mkdir()
        self.binary = Path(__file__).resolve()
        self.max_rss, self.max_wall, self.max_total = 200, 5, 500
        created = [self.write_case(i) for i in reversed(range(8))]
        self.snapshots = list(reversed(created))
        self.approved = inspect(self.directory, self.max_rss, self.max_wall)["sha256"]
        self.good = dict(differences=0, warnings=0, over_budget=False)
        self.audit = self.enterContext(patch.object(mixed_shadow, "audit_with_digest"))
        self.audit.side_effect = self.pass_audit
        self.concurrent = self.enterContext(patch.object(mixed_shadow, "concurrent_batch"))
        self.concurrent.return_value = dict(child_peaks_kib=[15, 9, 11, 12],
                                            sum_child_peaks_kib=47, slowest_ms=0.75)

    def write_case(self, index):
        stem = f"case-{index:02}"
        data = json.dumps({"input": index}).encode()
        (self.directory / f"{stem}.snapshot.json").write_bytes(data)
        (self.directory / f"{stem}.reference.json").write_text(json.dumps({"expected": index}))
        return data

    @staticmethod
    def report_digest(snapshot):
        return hashlib.sha256(b"report/" + snapshot).hexdigest()

    def pass_audit(self, data, *_args):
        return self.good, self.report_digest(data)

    def measure(self, **overrides):
        args = dict(directory=self.directory, binary=self.binary, approved=self.approved,
                    max_rss=self.max_rss, max_wall=self.max_wall, max_total=self.max_total)
        return mixed_shadow.measure(**(args | overrides))

    def test_audits_each_input_then_measures_ordered_distinct_batches(self):
        self.concurrent.side_effect = [
            dict(child_peaks_kib=[40, 9, 1, 2], sum_child_peaks_kib=52, slowest_ms=1.25),
            dict(child_peaks_kib=[25, 24, 23, 22], sum_child_peaks_kib=94, slowest_ms=2.5),
        ]
        self.assertEqual(self.measure(), dict(cases=8, batches=2, peak_rss_kib=40,
                                              peak_sum_kib=94, slowest_ms=2.5))
        self.assertEqual(self.audit.call_args_list, [
            call(data, {"expected": i}, str(self.binary), 3, self.max_rss, self.max_wall)
            for i, data in enumerate(self.snapshots)
        ])
        self.assertEqual(self.concurrent.call_args_list, [
            call(str(self.binary), [(data, self.report_digest(data)) for data in ordered],
                 self.max_rss, max_total_kib=self.max_total, output_limit=mixed_shadow.OUTPUT_LIMIT)
            for ordered in (self.snapshots[:4], self.snapshots[4:])
        ])

    def test_overlap_uses_distinct_inputs_and_aggregates_sampled_maxima(self):
        with patch.object(mixed_shadow, "observe", side_effect=[
            dict(simultaneous_plans=4, complete_sweeps=2,
                 sampled_peak_sum_rss_kib=40, sampled_peak_sum_pss_kib=31),
            dict(simultaneous_plans=4, complete_sweeps=1,
                 sampled_peak_sum_rss_kib=43, sampled_peak_sum_pss_kib=28),
        ]) as observe:
            report = self.measure(observe_overlap=True)
        self.assertEqual(report["overlap"], dict(
            batches_sampled=2, complete_sweeps=3,
            sampled_peak_sum_rss_kib=43, sampled_peak_sum_pss_kib=31,
        ))
        self.assertEqual(observe.call_args_list, [
            call(self.binary, [(data, bytes.fromhex(self.report_digest(data))) for data in batch],
                 output_limit=mixed_shadow.OUTPUT_LIMIT)
            for batch in (self.snapshots[:4], self.snapshots[4:])
        ])
        self.assertEqual(self.concurrent.call_count, 2)

    def test_optional_missing_overlap_omits_memory_estimates(self):
        with patch.object(mixed_shadow, "observe", side_effect=NoOverlappingSample()):
            report = self.measure(observe_overlap=True, allow_missing_overlap=True)
        self.assertEqual(report["overlap"], dict(batches_sampled=0, complete_sweeps=0))
        self.assertEqual(self.concurrent.call_count, 2)

    def test_optional_missing_overlap_retains_other_batches_samples(self):
        with patch.object(mixed_shadow, "observe", side_effect=[
            NoOverlappingSample(),
            dict(simultaneous_plans=4, complete_sweeps=1,
                 sampled_peak_sum_rss_kib=43, sampled_peak_sum_pss_kib=28),
        ]):
            report = self.measure(observe_overlap=True, allow_missing_overlap=True)
        self.assertEqual(report["overlap"], dict(
            batches_sampled=1, complete_sweeps=1,
            sampled_peak_sum_rss_kib=43, sampled_peak_sum_pss_kib=28,
        ))

    def test_strict_missing_overlap_stops_after_first_batch(self):
        with patch.object(mixed_shadow, "observe", side_effect=NoOverlappingSample()):
            with self.assertRaises(NoOverlappingSample):
                self.measure(observe_overlap=True)
        self.assertEqual(self.audit.call_count, 4)
        self.concurrent.assert_called_once()

    def test_optional_overlap_propagates_report_drift(self):
        with patch.object(mixed_shadow, "observe", side_effect=ValueError("concurrent report drift")):
            with self.assertRaisesRegex(ValueError, "concurrent report drift"):
                self.measure(observe_overlap=True, allow_missing_overlap=True)
        self.assertEqual(self.audit.call_count, 4)
        self.concurrent.assert_called_once()

    @unittest.skipUnless(sys.platform == "linux", "Linux procfs observation")
    def test_real_linux_observer_verifies_distinct_reports_and_reaps_children(self):
        self.binary = Path(sys.executable).resolve()
        children = []
        spawn = subprocess.Popen
        with TemporaryDirectory() as work:
            Path(work, "plan").write_text(
                "import sys, time\n"
                "payload = sys.stdin.buffer.read()\n"
                "time.sleep(0.05)\n"
                "sys.stdout.buffer.write(b'report/' + payload)\n",
                encoding="utf-8",
            )

            def launch(argv, **options):
                self.assertEqual(argv, [self.binary, "plan"])
                child = spawn(argv, cwd=work, **options)
                children.append(child)
                return child

            with patch("parallel_memory.subprocess.Popen", side_effect=launch):
                report = self.measure(observe_overlap=True, allow_missing_overlap=True)
                self.assertEqual(len(children), 8)
                self.assertTrue(all(child.poll() == 0 and child.stdout.closed for child in children))
                overlap = report["overlap"]
                self.assertIn(overlap["batches_sampled"], (0, 1, 2))
                if overlap["batches_sampled"]:
                    self.assertGreaterEqual(overlap["complete_sweeps"], overlap["batches_sampled"])
                    self.assertGreater(overlap["sampled_peak_sum_pss_kib"], 0)
                    self.assertLessEqual(overlap["sampled_peak_sum_pss_kib"],
                                         overlap["sampled_peak_sum_rss_kib"])
                else:
                    self.assertEqual(overlap, dict(batches_sampled=0, complete_sweeps=0))

                self.audit.reset_mock()
                first, second, *_ = self.snapshots
                swapped = {first: second, second: first}
                self.audit.side_effect = lambda data, *_: (
                    self.good, self.report_digest(swapped.get(data, data))
                )
                with self.assertRaisesRegex(ValueError, "concurrent report drift"):
                    self.measure(observe_overlap=True, allow_missing_overlap=True)
                self.assertEqual(self.audit.call_count, 4)
                self.assertEqual(len(children), 12)
                self.assertTrue(all(child.poll() is not None and child.stdout.closed for child in children))

    def test_overlap_is_disabled_by_default(self):
        with patch.object(mixed_shadow, "observe") as observe:
            self.assertNotIn("overlap", self.measure())
        observe.assert_not_called()

    def test_rejects_wrong_approval_invalid_limits_and_incomplete_batches_before_audit(self):
        for overrides in (
            {"approved": "0" * 64}, {"approved": "not-a-digest"},
            {"max_rss": True}, {"max_wall": 1.5}, {"max_total": 0}, {"max_total": -1},
        ):
            with self.subTest(overrides=overrides), self.assertRaises(ValueError):
                self.measure(**overrides)
        for count in (6, 3):
            for index in range(count, 8):
                for suffix in ("snapshot", "reference"):
                    (self.directory / f"case-{index:02}.{suffix}.json").unlink(missing_ok=True)
            with self.subTest(count=count), self.assertRaises(ValueError):
                self.measure(approved=inspect(self.directory, self.max_rss, self.max_wall)["sha256"])
        self.audit.assert_not_called()
        self.concurrent.assert_not_called()

    def test_serial_reports_with_warnings_differences_or_budget_overruns_stop_the_batch(self):
        for field, value in (("warnings", 1), ("differences", 1), ("over_budget", True)):
            self.audit.side_effect = None
            self.audit.return_value = ({**self.good, field: value}, self.report_digest(b"x"))
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.measure()
        self.concurrent.assert_not_called()

    def test_concurrent_report_digest_mismatch_stops_before_auditing_later_batches(self):
        def compare(_binary, cases, _max_rss, **_limits):
            first, expected = cases[0]
            self.assertEqual(expected, self.report_digest(first))
            if self.report_digest(b"changed report") != expected:
                raise ValueError("concurrent report drift")

        self.concurrent.side_effect = compare
        with self.assertRaisesRegex(ValueError, "concurrent report drift"):
            self.measure()
        self.assertEqual(self.audit.call_count, 4)
        self.concurrent.assert_called_once()

    def test_rejects_pair_changed_between_inventory_and_replay(self):
        original_corpus = mixed_shadow.corpus

        def corpus(directory):
            (directory / "case-00.snapshot.json").write_text('{"input":99}')
            yield from original_corpus(directory)

        with patch.object(mixed_shadow, "corpus", side_effect=corpus), self.assertRaises(ValueError):
            self.measure()
        self.audit.assert_not_called()
        self.concurrent.assert_not_called()

    def test_rejects_reference_changed_during_final_batch(self):
        def replay(*_args, **_limits):
            if self.concurrent.call_count == 2:
                (self.directory / "case-00.reference.json").write_text('{"expected":99}')
            return self.concurrent.return_value

        self.concurrent.side_effect = replay
        with self.assertRaises(ValueError):
            self.measure()
        self.assertEqual(self.audit.call_count, 8)
        self.assertEqual(self.concurrent.call_count, 2)


if __name__ == "__main__":
    unittest.main()
