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
        from unittest.mock import patch
        from scale_gate import concurrent_plans

        cases = [(data, hashlib.sha256(data).hexdigest()) for data in (b"first", b"second")]

        def replay(binary, source, *, output_limit):
            source.seek(0)
            data = source.read()
            return dict(child_max_rss_kib=len(data), wall_ns=1000000), data

        with patch("scale_gate.run_plan", replay):
            result = concurrent_plans("unused", cases, 6)
            self.assertEqual(result["child_peaks_kib"], [5, 6, 5, 6])
            self.assertEqual(result["sum_child_peaks_kib"], 22)
            with self.assertRaisesRegex(ValueError, "memory budget"):
                concurrent_plans("unused", cases, 5)
            with self.assertRaisesRegex(ValueError, "report drift"):
                concurrent_plans("unused", [cases[0], (b"wrong", cases[1][1])], 6)
