"""Offline checks for npm workspace replay and isolation evidence."""
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

import npm_workspace_oracle as oracle


class WorkspaceReplay(unittest.TestCase):
    def test_replay_uses_only_reviewed_cases(self):
        with patch.object(oracle, "compare_plan") as compare, patch("shutil.which") as which:
            self.assertEqual(oracle.replay(Path(__file__)), {"replayed": 26, "duplicate_names": 3})
            self.assertEqual(compare.call_count, len(oracle.CASES))
            which.assert_not_called()

    def test_manifest_order_and_job_binding(self):
        files = oracle.fixture(["packages/**"], oracle.NESTED)
        paths = sorted(set(files) - {"package.json"})
        shared = dict(affected_groups={"tools": paths},
                      blockers=["shared_resolution_disabled", "missing_base_lock"])
        owner = dict(manager="npm", members=paths, shared_lock=shared)
        jobs = [dict(manager="npm", workspace=path.rsplit("/", 1)[0],
                     updates=[dict(dep=dict(file=path))]) for path in paths]
        report = dict(warnings=[], workspaces=[owner], groups=[dict(name="tools", jobs=jobs)])

        def check():
            proc = subprocess.CompletedProcess([], 0, json.dumps(report).encode(), b"")
            with patch("subprocess.run", return_value=proc):
                oracle.compare_plan("cli", files, sorted(oracle.NESTED), ".")

        check()
        jobs[0]["workspace"] = jobs[1]["workspace"]
        with self.assertRaises(ValueError):
            check()

    def test_mismatch_never_prints_process_output(self):
        with patch.object(oracle, "compare_plan", side_effect=ValueError("private-output")):
            with self.assertRaises(oracle.ReplayMismatch) as raised:
                oracle.replay(Path(__file__))
        self.assertEqual(str(raised.exception), "npm workspace replay failed at case 1")
