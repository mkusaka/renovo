"""Offline checks for captured UTC windows and grouped planner decisions."""
import json
import subprocess
import unittest
from unittest.mock import patch

import age_migration_oracle as ages
import fixed_zone_oracle as zones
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

    def test_repeated_local_hour_requires_elapsed_age_and_exact_second(self):
        inputs = zones.fold_inputs()
        self.assertEqual(len(inputs), 2)
        self.assertEqual(sum(map(len, zones.regional_instants().values())), 200)
        for zone, values in inputs.items():
            self.assertEqual(zones.REGIONAL_WINDOWS[values["index"]], zones.FOLDS[zone][0])
        eligible = dict.fromkeys(inputs, [False, False, True, False])

        def plan(command, **kwargs):
            self.assertEqual(command, ["renovo", "plan"])
            request = json.loads(kwargs["input"])
            clock = request["time"]
            delta = clock["now"] - clock["published"]["npm:demo"]["1.0.1"]
            self.assertIn(delta, (0, 3599, 3600, 3601))
            config = json.loads(request["config"])
            self.assertEqual(config["schedule"], [zones.FOLDS[config["timezone"]][0]])
            self.assertEqual(config["minimumGroupSize"], 2)
            paths = ["api/package.json", "web/package.json"]
            jobs = []
            for path in paths:
                dep = dict(file=path, name="demo", manager="npm", datasource="npm", current="1.0.0")
                jobs.append(dict(manager="npm", workspace=path.split("/")[0], updates=[dict(dep=dep, next="1.0.1")]))
            group = dict(name="batch", checked_files=paths, jobs=jobs)
            report = dict(schema=1, dependencies=2, groups=[group] if delta == 3600 else [], warnings=[])
            return subprocess.CompletedProcess(command, 0, json.dumps(report).encode(), b"")

        with patch("subprocess.run", side_effect=plan) as runner:
            self.assertEqual(zones.check_folds("renovo", eligible), 8)
            self.assertEqual(runner.call_count, 8)
            with self.assertRaises(ValueError):
                zones.check_folds("renovo", dict.fromkeys(inputs, [True, False, True, False]))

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
