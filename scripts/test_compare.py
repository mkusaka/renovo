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
                {"manager": "npm", "workspace": ".", "updates": [update("b"), update("a")]}]}],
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
                                    capture_output=True, check=True, timeout=60, env={})

    def test_unchanged_groups_must_still_partition_jobs_correctly(self):
        jobs = self.actual["groups"][0]["jobs"]
        self.assertFalse(self.diff())
        for change in ({"manager": "bundler"}, {"workspace": "ui"}, {"extra": True}):
            before = jobs[0]
            jobs[0] = {**before, **change}
            with self.assertRaises(ValueError):
                self.diff()
            jobs[0] = before
        jobs.append({**jobs[0], "updates": [jobs[0]["updates"].pop()]})
        with self.assertRaises(ValueError):
            self.diff()
        jobs[1]["workspace"] = "ui"
        jobs[1]["updates"][0]["dep"]["file"] = "ui/package.json"
        self.assertTrue(self.diff())

    def test_shadow_requires_exact_manifest_receipts(self):
        group = self.actual["groups"][0]

        def validate():
            return compare.normalize(self.actual, reference=False, require_checked_files=True)

        with self.assertRaises(ValueError):
            validate()
        for invalid in ([], ["x"], ["package.json"] * 2, ["package.json", "x"]):
            group["checked_files"] = invalid
            with self.assertRaises(ValueError):
                validate()
        group["checked_files"] = ["package.json"]
        self.assertEqual(validate(), compare.normalize(self.ref, reference=True))
        rows = group["jobs"][0]["updates"]
        rows.append(rows[0])
        with self.assertRaises(ValueError):
            validate()
        rows.pop()
        for path in (".Git. ", "bad\nname", "bad\x80name"):
            for row in rows:
                row["dep"]["file"] = path
            group["checked_files"] = [path]
            with self.assertRaises(ValueError):
                validate()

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
