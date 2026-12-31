import hashlib
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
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
            call(target, workloads, 20, max_total_kib=50, output_limit=mixed.OUTPUT_LIMIT)
            for target in ("old", "new")
        ])
        self.assertEqual(verify.call_args_list, [call("old", "old-version"), call("new", "new-version")])

    def test_mismatched_build_reports_never_launch_a_concurrent_batch(self):
        with patch.object(mixed, "snapshots", return_value=(b"a", b"b", b"c", b"d")), \
                patch.object(mixed, "executable", return_value=("binary", "hash", "version")), \
                patch.object(mixed, "serial", side_effect=[(["a"] * 4, {}), (["b"] * 4, {})]), \
                patch.object(mixed, "concurrent_batch") as concurrent:
            with self.assertRaisesRegex(ValueError, "unmatched public reports"):
                mixed.measure(Path("corpus"), Path("catalog"), Path("new"), Path("old"), 20, 10, 50)
        concurrent.assert_not_called()

    def test_empty_plan_is_not_a_meaningful_performance_control(self):
        raw = b'{"schema":1,"groups":[],"warnings":[]}'
        with patch.object(mixed, "run_plan", return_value=({}, raw)):
            with self.assertRaisesRegex(ValueError, "expected nonempty public plan"):
                mixed.serial("binary", (b"input",), 20, 10)
