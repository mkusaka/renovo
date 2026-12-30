"""The dense benchmark must account for every edit, including its file and version."""
import json
import unittest

from scale_gate import dense_fixture, verify_dense


class DenseGate(unittest.TestCase):
    def setUp(self):
        snapshot = json.loads(dense_fixture(3))
        pins = json.loads(snapshot["files"]["package.json"])["dependencies"]
        self.updates = [
            {"dep": {"name": name, "current": pin, "manager": "npm",
                     "datasource": "npm", "file": "package.json"},
             "next": snapshot["releases"]["npm:" + name][0]}
            for name, pin in pins.items()
        ]
        job = {"manager": "npm", "workspace": ".", "updates": self.updates}
        group = {"name": "all", "checked_files": ["package.json"], "jobs": [job]}
        self.report = {"schema": 1, "dependencies": 3, "warnings": [], "groups": [group]}

    def test_all_edits_required_once(self):
        verify_dense(json.dumps(self.report), 3)
        self.updates[-1] = self.updates[0]
        with self.assertRaises(KeyError):
            verify_dense(json.dumps(self.report), 3)
        self.updates.pop()
        with self.assertRaises(ValueError):
            verify_dense(json.dumps(self.report), 3)

    def test_file_and_target_are_bound(self):
        for item, key, value in [(self.updates[1], "next", "1.0.0"),
                                 (self.updates[1]["dep"], "file", "other/package.json")]:
            original = item[key]
            item[key] = value
            with self.assertRaises(ValueError):
                verify_dense(json.dumps(self.report), 3)
            item[key] = original


class SparseGate(unittest.TestCase):
    def test_spurious_or_missing_checked_files_and_substituted_packages(self):
        from scale_gate import verify
        dep = dict(manager="npm", datasource="npm", current="1.0.0", name="widget",
                   file="projects/0/package.json")
        job = dict(manager="npm", workspace="projects/0", updates=[dict(dep=dep, next="1.1.0")])
        group = dict(name="all", jobs=[job], checked_files=[dep["file"]])
        report = dict(schema=1, dependencies=1, warnings=[], groups=[group])
        verify(json.dumps(report), 1)
        for target, key, value in [(dep, "name", "other"), (dep, "current", "1.0.1"),
                                   (dep, "datasource", "other"), (dep, "manager", "bun"),
                                   (group, "checked_files", []),
                                   (group, "checked_files", [dep["file"], "extra"])]:
            original = target[key]
            target[key] = value
            with self.assertRaises(ValueError):
                verify(json.dumps(report), 1)
            target[key] = original


class ConcurrentGate(unittest.TestCase):
    def test_independent_inputs_output_and_per_child_cap(self):
        import hashlib
        from scale_gate import concurrent_plans

        cases = [(data, hashlib.sha256(data).hexdigest())
                 for data in (b"first" * 65536, b"second" * 65536)]
        result = concurrent_plans("/bin/cat", cases, 1 << 30, command="-")
        self.assertEqual(result["concurrent_plans"], 4)
        self.assertEqual(len(result["child_peaks_kib"]), 4)
        self.assertEqual(result["sum_child_peaks_kib"], sum(result["child_peaks_kib"]))
        with self.assertRaisesRegex(ValueError, "memory budget"):
            concurrent_plans("/bin/cat", cases, 1, command="-")
        with self.assertRaisesRegex(ValueError, "report drift"):
            concurrent_plans("/bin/cat", [cases[0], (b"wrong", cases[1][1])], 1 << 30, command="-")

    def test_combined_peak_can_fail_with_all_children_within_budget(self):
        from unittest.mock import patch
        from subprocess import CompletedProcess
        from scale_gate import concurrent_plans

        cases = [(b"a", "a"), (b"b", "b")]
        child = CompletedProcess([], 0, stdout=b"3 1 a\n4 1 b\n3 1 a\n2 1 b\n", stderr=b"")
        with patch("scale_gate.subprocess.run", return_value=child):
            self.assertEqual(concurrent_plans("/bin/cat", cases, 4, max_total_kib=12)
                             ["sum_child_peaks_kib"], 12)
            with self.assertRaisesRegex(ValueError, "combined peak"):
                concurrent_plans("/bin/cat", cases, 4, max_total_kib=11)
            with self.assertRaisesRegex(ValueError, "child exceeded"):
                concurrent_plans("/bin/cat", cases, 3, max_total_kib=12)

    def test_missing_extra_and_invalid_measurements_fail_closed(self):
        from unittest.mock import patch
        from subprocess import CompletedProcess
        from scale_gate import concurrent_plans

        for output in (b"1 1 a\n" * 3, b"1 1 a\n" * 5, b"1 0 a\n" * 4,
                       b"0 1 a\n" * 4, b"1 1 a extra\n" * 4):
            child = CompletedProcess([], 0, stdout=output, stderr=b"")
            with patch("scale_gate.subprocess.run", return_value=child), self.assertRaises(ValueError):
                concurrent_plans("/bin/cat", [(b"a", "a")] * 2, 4)
