"""Offline checks for captured UTC windows and grouped planner decisions."""
import json
import unittest

import age_migration_oracle as ages
import schedule_oracle as oracle


class ScheduleOracle(unittest.TestCase):
    def setUp(self):
        self.report = oracle.load(oracle.REFERENCE.read_bytes())

    def test_boundaries_and_split_overnight(self):
        oracle.validate(self.report)
        rows = self.report["results"]
        self.assertEqual(rows["monthly"], rows["every month"])
        self.assertEqual(rows["monthly"][:5], "11110")
        self.assertEqual(rows["after 10pm and before 5am on friday"][15:18], "110")
        self.assertEqual(rows["* 1 L * *"][-2:], "01")
        self.assertEqual(rows["* 1 * FEB MON#1"], rows["* 1 1-7 FEB MON"])

    def test_shared_workspace_cutoffs_require_both_pinned_controls(self):
        patch = [{"elapsed": 88199, "pending": True}, {"elapsed": 88200, "pending": False}]
        published, windows = ages.workspace_windows(self.report, patch)
        self.assertEqual([(now - published, ready) for now, ready in windows],
                         [(88199, False), (88200, True), (91799, True), (91800, False)])
        with self.assertRaises(ValueError):
            ages.workspace_windows(self.report, patch[::-1])
        self.report["results"]["monthly"] = "1" * len(oracle.INSTANTS)
        with self.assertRaises(ValueError):
            ages.workspace_windows(self.report, patch)

    def test_corpus_must_match_pin_inputs_and_coverage(self):
        for key, altered in [
            ("revision", "0" * 40),
            ("instants", oracle.INSTANTS[::-1]),
            ("results", {}),
            ("results", dict(self.report["results"], monthly="")),
            ("results", dict(self.report["results"], monthly="2" * len(oracle.INSTANTS))),
        ]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                oracle.validate({**self.report, key: altered})

    def test_snapshot_has_explicit_time_and_exclusive_rules(self):
        snapshot = oracle.load(oracle.snapshot(oracle.INSTANTS[0]))
        self.assertEqual(snapshot["time"], {"now": 1704067200})
        rules = json.loads(snapshot["config"])["packageRules"]
        dependencies = json.loads(snapshot["files"]["package.json"])["dependencies"]
        self.assertEqual(len(dependencies), len(oracle.SCHEDULES))
        for i, text in enumerate(oracle.SCHEDULES):
            self.assertEqual(rules[i], {"matchPackageNames": [f"window-{i}"], "schedule": [text]})
            self.assertEqual(dependencies[f"window-{i}"], "1.0.0")
            self.assertEqual(snapshot["releases"][f"npm:window-{i}"], ["1.1.0"])

    def test_missing_and_extra_decisions_cannot_cancel(self):
        rows = self.report["results"]
        names = [f"window-{i}" for i, text in enumerate(oracle.SCHEDULES) if rows[text][0] == "1"]
        updates = [
            {"dep": {"name": name, "current": "1.0.0", "manager": "npm",
                     "datasource": "npm", "file": "package.json"}, "next": "1.1.0"}
            for name in names
        ]
        job = dict(manager="npm", workspace=".", updates=updates)
        plan = dict(schema=1, dependencies=len(rows), warnings=[], groups=[dict(name="batch", jobs=[job])])
        self.assertEqual(oracle.difference(self.report, 0, plan), 0)
        updates[0]["dep"]["name"] = f"window-{oracle.SCHEDULES.index('before 12am')}"
        self.assertEqual(oracle.difference(self.report, 0, plan), 2)
        updates.append(updates[0])
        with self.assertRaises(ValueError):
            oracle.difference(self.report, 0, plan)
        updates.pop()
        plan["warnings"].append("incomplete lookup")
        with self.assertRaises(ValueError):
            oracle.difference(self.report, 0, plan)


if __name__ == "__main__":
    unittest.main()
