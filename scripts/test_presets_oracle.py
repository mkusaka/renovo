"""Offline invariants for the pinned recommended preset capture."""
import unittest

import presets_oracle as oracle


class RecommendedTests(unittest.TestCase):
    def setUp(self):
        self.snapshot = oracle.SNAPSHOT.read_bytes()
        self.report = oracle.load(oracle.REFERENCE.read_bytes())

    def test_capture(self):
        oracle.validate(self.snapshot, self.report)
        self.assertEqual(len(self.report["selectors"]), 9)
        self.assertEqual(len(self.report["groups"]), 8)

    def test_fixed_snapshot(self):
        with self.assertRaises(ValueError):
            oracle.capture(None, self.snapshot + b" ")

    def test_projection_change(self):
        self.report["projection_sha256"] = "0" * 64
        with self.assertRaises(ValueError):
            oracle.validate(self.snapshot, self.report)

    def test_selector_change(self):
        self.report["selectors"][0]["slug"] = "changed"
        with self.assertRaises(ValueError):
            oracle.validate(self.snapshot, self.report)

    def test_merged_branches(self):
        groups = self.report["groups"]
        groups[0]["updates"].extend(groups.pop()["updates"])
        with self.assertRaises(ValueError):
            oracle.validate(self.snapshot, self.report)

    def test_duplicate_dependency(self):
        group = self.report["groups"][0]
        group["updates"].append(group["updates"][0])
        with self.assertRaises(ValueError):
            oracle.validate(self.snapshot, self.report)

    def test_inconsistent_release(self):
        self.report["groups"][0]["updates"][0]["next"] = "9.9.9"
        with self.assertRaises(ValueError):
            oracle.validate(self.snapshot, self.report)


if __name__ == "__main__":
    unittest.main()
