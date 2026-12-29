"""Deterministic checks of pinned comparison scope without Git or Node."""

from copy import deepcopy
import unittest

from yarn_oracle import CAPTURE, CASES, compare, fixture, load, receipts


class YarnComparison(unittest.TestCase):
    def setUp(self):
        self.reference = load(CAPTURE.read_bytes())
        pairs = receipts()
        self.runs = [
            (dict(deepcopy(row["group"]), name="weekly", display_names=row["displayNames"][:]), fixture(pairs, selected))
            for selected, row in zip(CASES, self.reference["results"], strict=True)
        ]

    def test_singleton_label_drift_fails(self):
        wrong = deepcopy(self.runs)
        wrong[0][0]["display_names"][0] = "weekly"
        with self.assertRaises(ValueError):
            compare(self.reference, wrong)

    def test_singletons_and_lock_only_rejections_are_visible(self):
        result = compare(self.reference, self.runs)
        self.assertEqual(result["display_name_matches"], 6)
        self.assertEqual(result["exact_lock_only_rejections"], 4)
        self.assertEqual(result["manifest_matches"], 3)

    def test_lock_observation_or_status_drift_fails(self):
        for key, bad in [("after", {}), ("lockOnly", {"demo": "updated"})]:
            ref = deepcopy(self.reference)
            ref["results"][0][key] = bad
            with self.assertRaises(ValueError):
                compare(ref, self.runs)

    def test_partial_branch_or_manifest_drift_fails(self):
        partial = deepcopy(self.runs)
        partial[2][0]["updates"].pop()
        different = deepcopy(self.runs)
        different[0][1]["package.json"] += "\n"
        renamed = deepcopy(self.runs)
        renamed[0][0]["name"] = "other"
        for candidate in (partial, different, renamed, self.runs[:-1]):
            with self.assertRaises(ValueError):
                compare(self.reference, candidate)


if __name__ == "__main__":
    unittest.main()
