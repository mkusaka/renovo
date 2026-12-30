"""Verify offline MR provenance, decisions and redacted failures."""
import json
import subprocess
import unittest
from unittest.mock import patch

import public_gitlab as gitlab


class PublicGitLab(unittest.TestCase):
    def test_source_is_preserved_only_for_the_foreign_branch_control(self):
        cases = list(gitlab.cases())
        original = json.loads((gitlab.FIXTURES / "public-gitlab.json").read_bytes())
        self.assertEqual(original["detailed_merge_status"], "mergeable")
        self.assertIsNone(original["closed_by"])
        self.assertIsNone(original["merge_commit_sha"])
        self.assertEqual(cases[0][0]["pages"], [[original]])
        ledger, = cases[0][0]["records"]
        self.assertNotEqual(original["source_branch"], ledger["branch"])
        self.assertEqual(cases[1][0]["pages"], [[dict(original, source_branch=ledger["branch"])]])
        self.assertEqual([action for _, action in cases], [
            "hold_foreign", "unchanged", "hold_foreign", "hold_foreign", "hold_incomplete",
            "hold_incomplete", "hold_manual", "hold_incomplete", None, None,
            "hold_incomplete", "hold_incomplete", None,
        ])

    def test_source_drift_stops_before_any_process(self):
        with patch.object(gitlab, "PUBLIC_SHA256", "0" * 64), patch("subprocess.run") as run:
            with self.assertRaises(ValueError):
                gitlab.replay("unused")
            run.assert_not_called()

    def test_replay_accepts_only_exact_results_from_offline_scm(self):
        replies = []
        for snapshot, action in gitlab.cases():
            if action is None:
                replies.append(subprocess.CompletedProcess([], 1, b"", b"renovo: invalid SCM snapshot\n"))
                continue
            observed = bool(snapshot["pages"][0])
            report = dict(group="weekly", action=action, number=133 if observed else None,
                          expected_head="e82eb4a098e32c796079ca3915e07487fc4db24c" if observed else None)
            replies.append(subprocess.CompletedProcess([], 0, json.dumps([report]).encode(), b""))
        with patch("subprocess.run", side_effect=replies) as run:
            self.assertEqual(gitlab.replay("cli"), 13)
            for call in run.call_args_list:
                self.assertEqual(call.args, (["cli", "scm"],))
                self.assertEqual(call.kwargs["env"], {})
                self.assertTrue(call.kwargs["capture_output"])
                self.assertNotIn("bearer", json.loads(call.kwargs["input"]))
        for index, bad in [
            (0, replies[1]),
            (8, subprocess.CompletedProcess([], 1, b"", b"unexpected failure")),
            (9, subprocess.CompletedProcess([], 1, b"[]", replies[9].stderr)),
        ]:
            with patch("subprocess.run", side_effect=[*replies[:index], bad]), self.assertRaises(ValueError):
                gitlab.replay("cli")

    def test_rehearsal_dispatches_only_the_offline_command(self):
        cases = list(gitlab.status_cases())
        self.assertEqual(len(cases), 24)
        replies = []
        for sample, expected in cases:
            self.assertNotIn("bearer", sample["scope"])
            if isinstance(expected, bytes):
                replies.append(subprocess.CompletedProcess([], 1, b"", expected))
            else:
                self.assertIs(expected["offline"], True)
                replies.append(subprocess.CompletedProcess([], 0, json.dumps(expected).encode(), b""))
        with patch("subprocess.run", side_effect=replies) as run:
            self.assertEqual(gitlab.replay_status("cli"), 24)
            for call in run.call_args_list:
                self.assertEqual(call.args, (["cli", "gitlab-status-replay"],))
                self.assertEqual(call.kwargs["env"], {})
                self.assertTrue(call.kwargs["capture_output"])
        wrong = subprocess.CompletedProcess([], 1, b"", b"renovo: GitLab inspection failed\n")
        for index, bad in [(0, replies[3]), (2, wrong), (15, replies[2]), (17, wrong), (18, replies[0]), (20, replies[3])]:
            with patch("subprocess.run", side_effect=[*replies[:index], bad]), self.assertRaises(ValueError):
                gitlab.replay_status("cli")
