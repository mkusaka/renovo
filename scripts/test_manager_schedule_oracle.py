"""Verify schedule oracle payloads and exact group comparison."""
import json
import subprocess
import unittest
from unittest.mock import patch

import manager_schedule_oracle as oracle


def expected_group(manager):
    row = oracle.MANAGERS[manager]
    dep = {field: row[field] for field in ("datasource", "file", "name", "current")}
    dep["manager"] = manager
    return dict(name=manager, updates=[dict(dep=dep, next=row["target"])])


def native_response(groups, warnings=()):
    native = [
        dict(name=group["name"], checked_files=[group["updates"][0]["dep"]["file"]],
             jobs=[dict(manager=group["name"], workspace=".", updates=group["updates"])])
        for group in groups
    ]
    return subprocess.CompletedProcess(
        [], 0, json.dumps(dict(schema=1, groups=native, warnings=list(warnings))).encode(), b""
    )


class ManagerScheduleOracleTests(unittest.TestCase):
    def setUp(self):
        self.configs = list(oracle.policies())
        npm = expected_group("npm")
        cargo = expected_group("cargo")
        self.reference = [
            [[] for _ in oracle.INSTANTS] for _ in self.configs
        ]
        self.reference[0][1] = [npm, cargo]
        self.reference[1][1] = [cargo]
        self.reference[1][3] = [npm]
        self.reference[4][0] = [npm]
        self.reference[6][7] = [npm]
        self.responses = [
            native_response(groups) for windows in self.reference for groups in windows
        ]

    @patch.object(oracle.subprocess, "run")
    def test_compares_all_profiles_and_keeps_manager_clear_values(self, run):
        run.side_effect = self.responses
        files = {"package.json": "original npm bytes", "Cargo.toml": "original Cargo bytes"}
        report = oracle.replay("renovo", files, self.configs, self.reference)
        self.assertEqual(report, dict(revision=oracle.REVISION, profiles=8, decisions=160, different=0))
        snapshots = [json.loads(call.kwargs["input"]) for call in run.call_args_list]
        self.assertTrue(all(snapshot["files"] == files for snapshot in snapshots))
        stride = len(oracle.INSTANTS)
        self.assertEqual([snap["time"]["now"] for snap in snapshots[:stride]], oracle.INSTANTS)
        self.assertEqual(
            [json.loads(snapshots[i * stride]["config"])["npm"]["schedule"] for i in (2, 3, 4)],
            [[], None, "at any time"],
        )

    @patch.object(oracle, "verify")
    @patch.object(oracle.subprocess, "run")
    def test_reference_capture_requires_an_object_envelope(self, run, verify):
        response = json.dumps({"scenarios": self.reference}).encode()
        run.return_value = subprocess.CompletedProcess([], 0, response, b"")
        self.assertEqual(oracle.capture("upstream", {}, self.configs), self.reference)
        verify.assert_called_once_with("upstream")
        run.return_value = subprocess.CompletedProcess([], 0, json.dumps(self.reference).encode(), b"")
        with self.assertRaises(ValueError):
            oracle.capture("upstream", {}, self.configs)

    @patch.object(oracle.subprocess, "run")
    def test_wrong_group_or_warning_fails_the_comparison(self, run):
        for wrong in (
            native_response([expected_group("npm")]),
            native_response([expected_group("npm"), expected_group("cargo")], ["unexpected"]),
        ):
            run.side_effect = [self.responses[0], wrong]
            with self.assertRaises(ValueError):
                oracle.replay("renovo", {}, self.configs, self.reference)
