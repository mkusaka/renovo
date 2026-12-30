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
        self.assertEqual([action for _, action in cases[:13]], [
            "hold_foreign", "unchanged", "hold_foreign", "hold_foreign", "hold_incomplete",
            "hold_incomplete", "hold_manual", "hold_incomplete", None, None,
            "hold_incomplete", "hold_incomplete", None,
        ])

    def test_recovery_keeps_local_iid_distinct_from_global_identity(self):
        cases = list(gitlab.cases())[13:]
        missing = dict(group="weekly", number=None, expected_head=None, action="hold_incomplete")
        self.assertEqual([expected for _, expected in cases], [
            missing, missing, "hold_incomplete", "create", "hold_incomplete", "hold_foreign",
            "hold_manual", None, None, None, None, "hold_incomplete", "close",
        ])
        self.assertFalse(cases[0][0]["records"])
        self.assertEqual(cases[1][0]["records"][0]["number"], 155016530)
        self.assertEqual(cases[1][0]["pages"][0][0]["iid"], 133)
        self.assertEqual(cases[2][0], dict(cases[3][0], complete=False))
        self.assertEqual(cases[3][0]["pages"], [[]])
        changed = cases[6][0]["pages"][0][0]
        self.assertEqual(changed["sha"], changed["diff_refs"]["head_sha"])
        self.assertNotEqual(changed["sha"], cases[6][0]["records"][0]["head"])
        for snapshot, _ in cases[-4:]:
            self.assertFalse(snapshot["desired"])
            first, second, terminal = snapshot["pages"]
            self.assertEqual(terminal, [])
            self.assertNotEqual(first[0]["iid"], second[0]["iid"])
        stale, clean = (sample["pages"][1][0] for sample, _ in cases[-2:])
        self.assertEqual(stale, dict(clean, diff_refs=dict(clean["diff_refs"], start_sha="c" * 40)))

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
            observed = bool(snapshot["pages"][0]) and any(record["number"] == 133 for record in snapshot["records"])
            report = dict(group="weekly", action=action if observed or action == "create" else "hold_incomplete",
                          number=133 if observed else None,
                          expected_head=snapshot["pages"][0][0]["sha"] if observed else None)
            replies.append(subprocess.CompletedProcess([], 0, json.dumps([report]).encode(), b""))
        with patch("subprocess.run", side_effect=replies) as run:
            self.assertEqual(gitlab.replay("cli"), 26)
            for call in run.call_args_list:
                self.assertEqual(call.args, (["cli", "scm"],))
                self.assertEqual(call.kwargs["env"], {})
                self.assertTrue(call.kwargs["capture_output"])
                self.assertNotIn("bearer", json.loads(call.kwargs["input"]))
        for index, bad in [
            (0, replies[1]),
            (8, subprocess.CompletedProcess([], 1, b"", b"unexpected failure")),
            (9, subprocess.CompletedProcess([], 1, b"[]", replies[9].stderr)),
            (13, replies[1]),
            (15, replies[16]),
            (24, replies[25]),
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
