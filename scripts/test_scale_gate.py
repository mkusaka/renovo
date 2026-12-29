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
