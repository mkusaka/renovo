"""Verify the modified timestamp probe and its strict planner controls."""
import json
import subprocess
import unittest
from unittest.mock import patch

import best_practices_oracle as oracle


BEHAVIOUR = "minimumReleaseAgeBehaviour"
REJECTION = b"renovo: invalid or unsupported config\n"


class OptionalNpmProbeTests(unittest.TestCase):
    def setUp(self):
        original = dict(
            extends=["config:best-practices", "group:definitelyTyped"],
            minimumReleaseAge="7 days",
            postUpdateOptions=["yarnDedupeHighest"],
        )
        kinds = ("major", "minor", "patch", "pinDigest", "pin", "replacement",
                 "lockFileMaintenance", "bump", "lockfileUpdate", "rollback")
        required = [
            dict(update_type=kind, effective_seconds=261000 if i < 4 else 0,
                 missing_timestamp_pending=i < 4, internal_checks_filter="strict",
                 package_manager_floor_seconds=259200, package_manager_sync=False,
                 synchronized_age_seconds=None)
            for i, kind in enumerate(kinds)
        ]
        modified = [dict(row, missing_timestamp_pending=False) for row in required]
        self.facts = dict(original=original, checks=required, modified_optional_checks=modified)
        self.report = dict(schema=1, full_config_supported=False, decisions=modified)

    @patch.object(oracle.subprocess, "run")
    def test_projects_the_single_root_option_and_checks_both_rejections(self, run):
        run.side_effect = [
            subprocess.CompletedProcess([], 0, json.dumps(self.report).encode(), b""),
            subprocess.CompletedProcess([], 1, b"", REJECTION),
            subprocess.CompletedProcess([], 1, b"", REJECTION),
        ]
        self.assertEqual(oracle.compare_modified_optional_npm_checks("renovo", self.facts),
                         dict(decisions=10, plan_rejections=2))
        inspect, full_plan, standalone_plan = run.call_args_list
        modified = dict(self.facts["original"], minimumReleaseAgeBehaviour="timestamp-optional")
        self.assertNotIn(BEHAVIOUR, self.facts["original"])
        self.assertEqual(inspect.args[0], ["renovo", "inspect-best-practices-ages", "--npm-checks"])
        self.assertEqual(json.loads(inspect.kwargs["input"]), modified)
        for plan, policy in ((full_plan, modified),
                             (standalone_plan, {BEHAVIOUR: "timestamp-optional"})):
            self.assertEqual(plan.args[0], ["renovo", "plan"])
            request = json.loads(plan.kwargs["input"])
            self.assertEqual(json.loads(request["config"]), policy)
            self.assertEqual((request["files"], request["releases"]), ({}, {}))

    @patch.object(oracle.subprocess, "run")
    def test_rejects_unexpected_reference_policy_changes_before_running_native(self, run):
        self.facts["modified_optional_checks"][0]["effective_seconds"] += 1
        with self.assertRaises(ValueError):
            oracle.compare_modified_optional_npm_checks("renovo", self.facts)
        run.assert_not_called()

    @patch.object(oracle.subprocess, "run")
    def test_rejects_native_mismatch_or_wrong_rejection(self, run):
        wrong = dict(self.report, full_config_supported=True)
        report = subprocess.CompletedProcess([], 0, json.dumps(self.report).encode(), b"")
        native_failures = (
            [subprocess.CompletedProcess([], 0, json.dumps(wrong).encode(), b"")],
            [report, subprocess.CompletedProcess([], -11, b"", REJECTION)],
            [report, subprocess.CompletedProcess([], 1, b"", b"renovo: invalid snapshot\n")],
        )
        for responses in native_failures:
            with self.subTest(responses=responses):
                run.side_effect = responses
                with self.assertRaises(ValueError):
                    oracle.compare_modified_optional_npm_checks("renovo", self.facts)
