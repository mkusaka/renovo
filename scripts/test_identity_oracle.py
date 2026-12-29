"""Integrity and coverage checks for pinned branch identity partitions."""
import hashlib
import unittest

import compare
from identity_oracle import FIXTURES, PROVIDERS, RELEASES, display, snapshot


class BranchIdentity(unittest.TestCase):
    def test_retained_reports_cover_every_manager_and_release_once(self):
        for case, count in [("identity", 4), ("slug", 4), ("slug-manager", 12)]:
            with self.subTest(case=case):
                raw = (FIXTURES / f"{case}.snapshot.json").read_bytes()
                report = compare.load((FIXTURES / f"{case}.reference.json").read_bytes())
                self.assertEqual(raw, snapshot(case))
                self.assertEqual(report["snapshot_sha256"], hashlib.sha256(raw).hexdigest())
                self.assertEqual(report["revision"], compare.REVISION)
                groups, warnings = compare.normalize(report, reference=True)
                self.assertFalse(warnings)
                self.assertEqual(groups.total(), count)
                self.assertEqual(len({g["branch"] for g in report["groups"]}), count)
                for group in report["groups"]:
                    self.assertEqual(group["name"], display(case, group["branch"]))
                expected = [(m, d, "widget", "1.0.0", f, v) for m, d, f in PROVIDERS for v in RELEASES]
                actual = [row for _, rows in groups.elements() for row in rows]
                self.assertCountEqual(expected, actual)

    def test_new_or_unexpected_branch_names_need_manual_review(self):
        for branch in ["renovate/major-4-platform", "renovate/major-2-tooling", "renovate/patch-bun"]:
            with self.assertRaises(ValueError):
                display("slug", branch)
