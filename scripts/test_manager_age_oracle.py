"""Check the native comparison payload, including missing timestamps."""
import json
import subprocess
import unittest
from unittest.mock import patch

import manager_age_oracle as oracle


def report(groups, warnings):
    rows = []
    for group in groups:
        update, = group["updates"]
        dep = update["dep"]
        rows.append(dict(name=group["name"], checked_files=[dep["file"]],
                         jobs=[dict(manager=dep["manager"], workspace=".", updates=[update])]))
    return subprocess.CompletedProcess(
        [], 0, json.dumps(dict(schema=1, groups=rows, warnings=warnings)).encode(), b""
    )


class ManagerAgeOracleTests(unittest.TestCase):
    @patch.object(oracle.subprocess, "run")
    def test_sends_missing_and_exact_cutoff_publication_times(self, run):
        configs = list(oracle.policies())
        missing = dict(groups=[], missing=["npm:oxfmt", "crate:rustix"])
        held = dict(groups=[], missing=[])
        dep = dict(manager="npm", datasource="npm", name="oxfmt",
                   current="0.81.0", file="package.json")
        group = dict(name="npm", updates=[dict(dep=dep, next="0.81.1")])
        windows = [[missing if age is None else held for age in oracle.ELAPSED] for _ in configs]
        windows[1][oracle.ELAPSED.index(30)] = dict(groups=[group], missing=[])
        run.side_effect = [
            report(row["groups"], [f"{key}: missing release timestamp" for key in row["missing"]])
            for profile in windows for row in profile
        ]
        files = {"package.json": "public npm manifest", "Cargo.toml": "public Cargo manifest"}

        result = oracle.replay("renovo", files, configs, windows)
        self.assertEqual(result, dict(revision=oracle.REVISION, profiles=6, decisions=192, different=0))
        calls = run.call_args_list
        cutoff = len(oracle.ELAPSED) + oracle.ELAPSED.index(30)
        request = json.loads(calls[cutoff].kwargs["input"])
        self.assertEqual(request["time"]["published"]["npm:oxfmt"]["0.81.1"], oracle.MONDAY - 30)
        self.assertEqual(json.loads(calls[0].kwargs["input"])["time"]["published"], {})
        self.assertEqual(request["files"], files)

    @patch.object(oracle.subprocess, "run")
    def test_missing_timestamp_warning_must_match_affected_candidate(self, run):
        run.return_value = report([], ["crate:rustix: missing release timestamp"])
        rows = [[dict(groups=[], missing=["npm:oxfmt"]) for _ in oracle.ELAPSED]]
        with self.assertRaises(ValueError):
            oracle.replay("renovo", {}, [next(oracle.policies())], rows)
