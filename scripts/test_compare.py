"""Synthetic protocol tests only. These fixtures do not represent upstream output."""

import hashlib
import json
import unittest
from unittest.mock import patch

import compare


def update(name):
    return {"dep": {"manager": "npm", "datasource": "npm", "name": name,
                    "current": "^1.0.0", "file": "package.json"}, "next": "^1.1.0"}


class CompareTests(unittest.TestCase):
    def setUp(self):
        self.snapshot = b"{}"
        self.ref = {
            "schema": 1, "revision": compare.REVISION,
            "snapshot_sha256": hashlib.sha256(self.snapshot).hexdigest(),
            "groups": [{"name": "tools", "updates": [update("a"), update("b")]}],
            "warnings": ["a", "b"],
        }
        self.actual = {
            "schema": 1, "groups": [{"name": "tools", "jobs": [
                {"updates": [update("b")]}, {"updates": [update("a")]}]}],
            "warnings": ["b", "a"],
        }

    def diff(self):
        return compare.normalize(self.ref, reference=True) != compare.normalize(
            self.actual, reference=False
        )

    @patch("builtins.print")
    @patch("compare.subprocess.run")
    def test_execute(self, run, _print):
        run.return_value.stdout = json.dumps(self.actual).encode()
        self.assertEqual(compare.compare(self.snapshot, self.ref, "renovo"), 0)
        run.assert_called_once_with(["renovo", "plan"], input=self.snapshot,
                                    capture_output=True, check=True, timeout=60)

    def test_exact_update(self):
        self.ref["groups"][0]["updates"][0]["next"] = "1.1.0"
        self.assertTrue(self.diff())

    def test_warning_count(self):
        self.actual["warnings"].append("a")
        self.assertTrue(self.diff())

    def test_group_name(self):
        self.actual["groups"][0]["name"] = "other"
        self.assertTrue(self.diff())

    def test_duplicate_update(self):
        self.ref["groups"][0]["updates"].append(update("a"))
        self.assertTrue(self.diff())

    def test_invalid_data(self):
        self.actual["schema"] = True
        with self.assertRaises(ValueError):
            self.diff()
        with self.assertRaises(ValueError):
            compare.load(b'{"a": 1, "a": 1}')

    def test_wrong_snapshot(self):
        with self.assertRaises(ValueError):
            compare.compare(b"wrong", self.ref, "renovo")

    def test_wrong_revision(self):
        self.ref["revision"] = "wrong"
        with self.assertRaises(ValueError):
            compare.compare(self.snapshot, self.ref, "renovo")


if __name__ == "__main__":
    unittest.main()
