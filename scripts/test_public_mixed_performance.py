import hashlib
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from types import SimpleNamespace
from unittest.mock import call, patch

import public_mixed_performance as mixed
from public_performance import snapshot_input


class PublicMixedPerformance(unittest.TestCase):
    def test_validates_exact_catalog_coverage_and_all_snapshot_bytes(self):
        with TemporaryDirectory() as work:
            root = Path(work)
            manifest_hashes = {}
            entries = {}
            inputs = []
            for index, name in enumerate(mixed.PROJECTS):
                folder = root / name
                folder.mkdir()
                source = f"fixture {index}"
                (folder / "manifest").write_text(source, encoding="utf-8")
                manifest_hashes[name] = dict(files={"manifest": hashlib.sha256(source.encode()).hexdigest()})
                releases = {f"fixture:{index}": ["1.2.3"]}
                data = json.dumps(snapshot_input({"manifest": source}, releases), sort_keys=True).encode()
                inputs.append(data)
                entries[name] = dict(snapshot_sha256=hashlib.sha256(data).hexdigest(), releases=releases)
            inventory = root / "inventory.json"
            inventory.write_text(json.dumps(manifest_hashes), encoding="utf-8")
            catalog = root / "catalog.json"
            catalog.write_text(json.dumps(dict(schema=1, projects=entries)), encoding="utf-8")
            with patch.object(mixed, "INVENTORY", inventory):
                self.assertEqual(mixed.snapshots(root, catalog), tuple(inputs))
                source = root / mixed.PROJECTS[-1] / "manifest"
                original = source.read_text(encoding="utf-8")
                source.write_text("modified fixture", encoding="utf-8")
                with self.assertRaisesRegex(ValueError, "snapshot mismatch"):
                    mixed.snapshots(root, catalog)
                source.write_text(original, encoding="utf-8")
                entries[mixed.PROJECTS[-1]]["snapshot_sha256"] = "0" * 64
                catalog.write_text(json.dumps(dict(schema=1, projects=entries)), encoding="utf-8")
                with self.assertRaisesRegex(ValueError, "frozen snapshot digest mismatch"):
                    mixed.snapshots(root, catalog)
                entries.pop(mixed.PROJECTS[-1])
                catalog.write_text(json.dumps(dict(schema=1, projects=entries)), encoding="utf-8")
                with self.assertRaisesRegex(ValueError, "project coverage mismatch"):
                    mixed.snapshots(root, catalog)

    @patch.object(mixed, "verify_executable")
    @patch.object(mixed, "concurrent_batch")
    @patch.object(mixed, "serial")
    @patch.object(mixed, "executable")
    @patch.object(mixed, "snapshots")
    def test_builds_replay_identical_ordered_cases_and_report_aggregates(
            self, snapshots, executable, serial, concurrent, verify):
        inputs = (b"npm", b"go", b"cargo", b"ruby")
        fingerprints = ["a", "b", "c", "d"]
        snapshots.return_value = inputs
        executable.side_effect = [("new", "new-digest", "new-version"), ("old", "old-digest", "old-version")]
        metrics = dict(peak_rss_kib=17, slowest_ms=0.25)
        serial.side_effect = [(fingerprints, metrics), (list(fingerprints), metrics)]
        concurrent.return_value = dict(child_peaks_kib=[10, 11, 12, 13], sum_child_peaks_kib=46, slowest_ms=1)
        result = mixed.measure(Path("corpus"), Path("catalog"), Path("new"), Path("old"), 20, 10, 50)
        self.assertEqual(result, dict(cases=4, baseline=dict(serial=metrics, concurrent=dict(
            peak_rss_kib=13, sum_child_peaks_kib=46, slowest_ms=1)), candidate=dict(
            serial=metrics, concurrent=dict(peak_rss_kib=13, sum_child_peaks_kib=46, slowest_ms=1))))
        self.assertEqual(serial.call_args_list, [call("old", inputs, 20, 10), call("new", inputs, 20, 10)])
        workloads = list(zip(inputs, fingerprints, strict=True))
        self.assertEqual(concurrent.call_args_list, [
            call(target, workloads, 20, max_total_kib=50, output_limit=mixed.OUTPUT_LIMIT,
                 max_concurrent_ms=None)
            for target in ("old", "new")
        ])
        self.assertEqual(verify.call_args_list, [call("old", "old-version"), call("new", "new-version")])

    def test_duration_budget_compares_raw_nanoseconds(self):
        workloads = [(b"snapshot", str(index)) for index in range(4)]
        binary = Path(__file__)
        with patch("scale_gate.subprocess.run") as run:
            for elapsed in (1_000_000, 1_000_001):
                with self.subTest(elapsed=elapsed):
                    run.return_value = SimpleNamespace(
                        stderr=b"", stdout=f"1 1 0\n1 1 1\n1 1 2\n1 {elapsed} 3\n".encode(),
                    )
                    self.assertEqual(mixed.concurrent_batch(binary, workloads, 4)["slowest_ms"], 1)
                    if elapsed == 1_000_000:
                        result = mixed.concurrent_batch(binary, workloads, 4, max_concurrent_ms=1)
                        self.assertEqual(result["slowest_ms"], 1)
                    else:
                        with self.assertRaisesRegex(ValueError, "exceeded duration budget"):
                            mixed.concurrent_batch(binary, workloads, 4, max_concurrent_ms=1)

    def test_invalid_duration_budget_stops_before_loading_inputs(self):
        with patch.object(mixed, "snapshots") as snapshots:
            for invalid in (0, -1, True, 1.5):
                with self.subTest(invalid=invalid), self.assertRaisesRegex(ValueError, "duration budget"):
                    mixed.measure(Path("corpus"), Path("catalog"), Path("new"), Path("old"), 20, 10, 50,
                                  max_concurrent_ms=invalid)
        snapshots.assert_not_called()

    def test_mismatched_build_reports_never_launch_a_concurrent_batch(self):
        with patch.object(mixed, "snapshots", return_value=(b"a", b"b", b"c", b"d")), \
                patch.object(mixed, "executable", return_value=("binary", "hash", "version")), \
                patch.object(mixed, "serial", side_effect=[(["a"] * 4, {}), (["b"] * 4, {})]), \
                patch.object(mixed, "concurrent_batch") as concurrent:
            with self.assertRaisesRegex(ValueError, "unmatched public reports"):
                mixed.measure(Path("corpus"), Path("catalog"), Path("new"), Path("old"), 20, 10, 50)
        concurrent.assert_not_called()

    @patch.object(mixed, "verify_executable")
    @patch.object(mixed, "concurrent_batch")
    @patch.object(mixed, "serial")
    @patch.object(mixed, "executable")
    @patch.object(mixed, "snapshots")
    def test_repeats_alternate_both_phases_and_summarize_by_build(
            self, snapshots, executable, serial, concurrent, verify):
        inputs = (b"npm", b"go", b"cargo", b"ruby")
        expected = ("a", "b", "c", "d")
        snapshots.return_value = inputs
        executable.side_effect = [("new", "new-digest", "new-version"), ("old", "old-digest", "old-version")]
        serial.side_effect = [
            (expected, dict(peak_rss_kib=5, slowest_ms=value)) for value in (2, 1, 3, 4, 8, 6)
        ]
        concurrent.side_effect = [
            dict(child_peaks_kib=[1, 2, 3, 4], sum_child_peaks_kib=10, slowest_ms=value)
            for value in (20, 10, 30, 40, 80, 60)
        ]
        result = mixed.measure(Path("corpus"), Path("catalog"), Path("new"), Path("old"), 20, 10, 50, repeats=3)
        order = ("old", "new", "new", "old", "old", "new")
        self.assertEqual(serial.call_args_list, [call(target, inputs, 20, 10) for target in order])
        self.assertEqual(concurrent.call_args_list, [
            call(target, list(zip(inputs, expected)), 20, max_total_kib=50,
                 output_limit=mixed.OUTPUT_LIMIT, max_concurrent_ms=None) for target in order
        ])
        snapshots.assert_called_once()
        self.assertEqual(executable.call_count, 2)
        self.assertEqual(verify.call_args_list, [call("old", "old-version"), call("new", "new-version")] * 3)
        self.assertEqual((result["cases"], result["repeats"]), (4, 3))
        self.assertEqual(result["baseline"]["serial"]["slowest_ms"], dict(min=2, median=4, max=8))
        self.assertEqual(result["candidate"]["concurrent"], dict(
            peak_rss_kib=dict(min=4, median=4, max=4),
            sum_child_peaks_kib=dict(min=10, median=10, max=10),
            slowest_ms=dict(min=10, median=30, max=60)))

    def test_report_drift_between_pairs_stops_before_next_batch(self):
        row = dict(child_peaks_kib=[1, 1, 1, 1], sum_child_peaks_kib=4, slowest_ms=1)
        with patch.object(mixed, "snapshots", return_value=(b"a", b"b", b"c", b"d")), \
                patch.object(mixed, "executable", return_value=("binary", "hash", "version")), \
                patch.object(mixed, "verify_executable"), \
                patch.object(mixed, "serial", side_effect=[(["a"] * 4, {}), (["a"] * 4, {}), (["b"] * 4, {})]), \
                patch.object(mixed, "concurrent_batch", return_value=row) as concurrent:
            with self.assertRaisesRegex(ValueError, "unmatched public reports"):
                mixed.measure(Path("corpus"), Path("catalog"), Path("new"), Path("old"), 20, 10, 50, repeats=2)
        self.assertEqual(concurrent.call_count, 2)

    def test_empty_plan_is_not_a_meaningful_performance_control(self):
        raw = b'{"schema":1,"groups":[],"warnings":[]}'
        with patch.object(mixed, "run_plan", return_value=({}, raw)):
            with self.assertRaisesRegex(ValueError, "expected nonempty public plan"):
                mixed.serial("binary", (b"input",), 20, 10)

class PublicSampleCost(unittest.TestCase):
    def test_cost_rounds_use_identical_audited_digest_inputs_and_remain_separate(self):
        cases = [b"npm", b"go", b"cargo", b"ruby"]
        fingerprints = [hashlib.sha256(row).hexdigest() for row in cases]
        serial = dict(peak_rss_kib=17, slowest_ms=0.25)
        concurrent = dict(child_peaks_kib=[10, 11, 12, 13],
                          sum_child_peaks_kib=46, slowest_ms=1)
        observed = dict(by_active_count={},
                        sampled_cost=dict(sampled_rss_gib_seconds=None,
                                          sampled_pss_gib_seconds=None,
                                          verified_plans=4))
        with patch.object(mixed, "snapshots", return_value=tuple(cases)), \
                patch.object(mixed, "executable", side_effect=[
                    ("new", "new-digest", "new-version"), ("old", "old-digest", "old-version")]), \
                patch.object(mixed, "serial", return_value=(fingerprints, serial)), \
                patch.object(mixed, "concurrent_batch", return_value=concurrent), \
                patch.object(mixed, "verify_executable"), \
                patch.object(mixed, "observe_usage", return_value=observed) as observer:
            result = mixed.measure(Path("corpus"), Path("catalog"), Path("new"),
                                   Path("old"), 20, 10, 50, sample_cost=True)
        expected = list(zip(cases, [bytes.fromhex(digest) for digest in fingerprints]))
        self.assertEqual(observer.call_args_list, [
            call("old", expected, output_limit=mixed.OUTPUT_LIMIT),
            call("new", expected, output_limit=mixed.OUTPUT_LIMIT),
        ])
        self.assertEqual(result["sampled_cost_rounds"], {"baseline": [observed], "candidate": [observed]})
        self.assertEqual(result["candidate"]["concurrent"]["sum_child_peaks_kib"], 46)
