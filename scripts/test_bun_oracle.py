"""Hold manager mapping and independent artifact checks to explicit evidence."""

from copy import deepcopy
import unittest

from bun_oracle import CAPTURE, CASES, compare, evidence, fixture, load


class BunComparison(unittest.TestCase):
    def setUp(self):
        self.ref = load(CAPTURE.read_bytes())
        pairs = evidence()
        self.runs = []
        for selected, row in zip(CASES, self.ref["results"], strict=True):
            group = dict(deepcopy(row["group"]), name="weekly", display_names=row["displayNames"][:])
            self.runs.append((group, fixture(pairs, selected)))

    def test_singleton_label_drift_fails(self):
        wrong = deepcopy(self.runs)
        wrong[0][0]["display_names"][0] = "weekly"
        with self.assertRaises(ValueError):
            compare(self.ref, wrong)

    def test_labels_and_manifests_match(self):
        report = compare(self.ref, self.runs)
        self.assertEqual(report["manager_identity_matches"], 4)
        self.assertEqual(report["display_name_matches"], 6)
        self.assertEqual(report["manifest_matches"], 3)

    def test_unexpected_manager_or_missing_lock_is_not_normalized(self):
        wrong = deepcopy(self.ref)
        wrong["results"][0]["group"]["updates"][0]["dep"]["manager"] = "npm"
        missing = deepcopy(self.ref)
        missing["results"][0]["lockFiles"] = []
        for candidate in (wrong, missing, dict(self.ref, withoutLock=1)):
            with self.assertRaises(ValueError):
                compare(candidate, self.runs)

    def test_partial_update_or_non_target_change_is_detected(self):
        partial = deepcopy(self.runs)
        partial[2][0]["updates"].pop()
        changed = deepcopy(self.runs)
        changed[1][1]["bun.lock"] += "\n"
        for runs in (partial, changed, self.runs[1:]):
            with self.assertRaises(ValueError):
                compare(self.ref, runs)


if __name__ == "__main__":
    unittest.main()
