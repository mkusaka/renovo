"""Verify public policy probe routing and mismatch detection."""
import json
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import best_practices_oracle as oracle


def results():
    ready = {}
    expected = []
    for name, (current, target) in oracle.ESLINT_PATCHES.items():
        group = "definitelyTyped" if name.startswith("@types/") else "all non-major dependencies"
        expected.append(dict(name=name, group=group, decisions=[
            dict(pending=True, has_timestamp=False),
            dict(pending=True, has_timestamp=True),
            dict(pending=False, has_timestamp=True),
        ]))
        dep = dict(manager="npm", datasource="npm", name=name, current=current, file="package.json")
        ready.setdefault(group, []).append(dict(dep=dep, next="^" + target))
    groups = [
        dict(name=name, checked_files=["package.json"],
             jobs=[dict(manager="npm", workspace=".", updates=updates)])
        for name, updates in ready.items()
    ]
    missing = [f"npm:{name}: missing release timestamp" for name in oracle.ESLINT_PATCHES]
    reports = [dict(schema=1, warnings=missing, groups=[]),
               dict(schema=1, warnings=[], groups=[]),
               dict(schema=1, warnings=[], groups=groups)]
    return expected, reports


class ManifestPatchProbeTests(unittest.TestCase):
    def compare(self, expected, reports):
        responses = [SimpleNamespace(stdout=json.dumps(report).encode(), stderr=b"") for report in reports]
        with patch.object(oracle.subprocess, "run", side_effect=responses) as run:
            result = oracle.compare_eslint_patches("renovo", "verified-manifest-bytes", expected)
        return result, [json.loads(call.kwargs["input"]) for call in run.call_args_list]

    def test_checks_three_timestamps_with_actual_manifest_and_ordered_policy(self):
        expected, reports = results()
        result, snapshots = self.compare(expected, reports)
        self.assertEqual(result, dict(declarations=4, decisions=12, different=0))
        self.assertEqual({row["files"]["package.json"] for row in snapshots}, {"verified-manifest-bytes"})
        self.assertFalse(snapshots[0]["time"]["published"])
        for snapshot, age in zip(snapshots[1:], (260999, 261000), strict=True):
            dates = {date for versions in snapshot["time"]["published"].values() for date in versions.values()}
            self.assertEqual(dates, {oracle.ESLINT_PROBE_NOW - age})
        config = json.loads(snapshots[2]["config"])
        self.assertEqual(config["extends"], ["group:allNonMajor"])
        self.assertEqual(config["packageRules"][-1]["matchPackageNames"], ["@types/**"])

    def test_rejects_planner_group_age_or_warning_disagreement(self):
        for probe in ("wrong_group", "early_update", "missing_warning"):
            with self.subTest(probe=probe):
                expected, reports = results()
                if probe == "wrong_group":
                    reports[2]["groups"][0]["name"] = "other"
                elif probe == "early_update":
                    reports[1]["groups"] = reports[2]["groups"]
                else:
                    reports[0]["warnings"].pop()
                with self.assertRaises(ValueError):
                    self.compare(expected, reports)
