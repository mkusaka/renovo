"""Deterministic checks of pinned comparison scope without Git or Node."""

from copy import deepcopy
import unittest

from yarn_oracle import (CAPTURE, CASES, INTERNAL_FLAGS, TOOL_FLAGS, check_decisions, compare,
                         fixture, internal_patch, load, receipts)


class YarnComparison(unittest.TestCase):
    def setUp(self):
        self.reference = load(CAPTURE.read_bytes())
        pairs = receipts()
        self.runs = [
            (dict(deepcopy(row["group"]), name="weekly", display_names=row["displayNames"][:]), fixture(pairs, selected))
            for selected, row in zip(CASES, self.reference["results"], strict=True)
        ]

    def test_internal_flags_and_skip_order_are_independent(self):
        flags = INTERNAL_FLAGS + TOOL_FLAGS
        skipped = [[*row[:3], "internal-package" if row[3] else "ignored"] for row in flags]
        ignored = [[*row[:3], "ignored"] for row in flags]
        decisions = [skipped, skipped, ignored, skipped, ignored]
        check_decisions(flags, decisions)
        bad = deepcopy(skipped)
        bad[0][1], bad[0][2] = bad[0][2], bad[0][1]
        for wrong in (decisions[:-1], [bad, *decisions[1:]], [*decisions[:3], ignored, ignored]):
            with self.assertRaises(ValueError):
                check_decisions(flags, wrong)
        flags = deepcopy(flags)
        flags[0][-1] = 1
        with self.assertRaises(ValueError):
            check_decisions(flags, decisions)

    def test_internal_patch_keeps_alias_key_and_unrelated_owner(self):
        partial = internal_patch(False)
        full = internal_patch(True)
        self.assertEqual(set(partial), {"web/package.json", "other/package.json"})
        self.assertEqual(set(full) - set(partial), {"web/pkg/app/package.json"})
        self.assertEqual(partial["other/package.json"], full["other/package.json"])
        for patch, version in [(partial, "1.0.0"), (full, "1.1.0")]:
            self.assertEqual(load(patch["web/package.json"])["dependencies"],
                             {"local": "npm:remote@" + version, "outside": "npm:local@1.1.0"})
        self.assertEqual(partial, internal_patch(False))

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
