"""Offline provenance and negative controls for the historical Actions PR projection."""
from copy import deepcopy
import unittest
from unittest.mock import patch

import public_action_lifecycle as history


class ActionLifecycle(unittest.TestCase):
    def setUp(self):
        cases = history.load((history.FIXTURES / "public-actions-history.json").read_bytes())
        self.cases = {k: row for k, row in cases.items() if k.startswith("ghactivity-")}
        self.assertEqual(set(self.cases), {"ghactivity-pr477", "ghactivity-pr487"})

    def test_real_checks_stay_head_bound_and_do_not_replace_approval(self):
        heads, runs = set(), set()
        for key, case in self.cases.items():
            data = history.evidence(key, case)
            original = deepcopy(data)
            heads.add(data["pull"]["head"]["sha"])
            runs.update(row["id"] for row in data["runs"]["check_runs"])
            controls = list(history.controls(data, case["path"], "a" * 40, "c" * 40))
            self.assertEqual([status for _, status in controls], [
                "hold_changed", "hold_pull_request", "hold_reviews", "checks_passed",
                "hold_checks", "hold_checks", "hold_checks", "hold_checks", "hold_approval", "hold_incomplete",
            ])
            first = controls[0][0]["observed"]
            self.assertEqual(first["before"], data["pull"])
            self.assertEqual(first["after"], data["pull"])
            self.assertEqual(first["runs"], data["runs"])
            self.assertEqual(first["review_pages"], [[]])
            self.assertEqual(controls[2][0]["observed"]["review_pages"], [[]])
            self.assertEqual(controls[3][0]["observed"]["runs"], data["runs"])
            self.assertEqual(data, original)
            for request, _ in controls:
                self.assertNotIn("bearer", request)
                updates = request["expected"]["group"]["updates"]
                self.assertEqual([row["dep"]["file"] for row in updates], [case["path"]] * 2)
                self.assertEqual([row["next"] for row in updates], ["c" * 40] * 2)
        self.assertEqual((len(heads), len(runs)), (2, 14))

    def test_scope_and_fixture_drift_prevent_dispatch(self):
        key, case = next(iter(self.cases.items()))
        with patch.object(history, "check") as run:
            with self.assertRaises(ValueError):
                history.replay("unused", key, dict(case, merge="c" * 40), "a" * 40, "b" * 40)
            with patch.object(history, "DIGEST", "0" * 64), self.assertRaises(ValueError):
                history.replay("unused", key, case, "a" * 40, "b" * 40)
            run.assert_not_called()

    def test_replay_dispatches_every_control(self):
        with patch.object(history, "check") as run:
            for key, case in self.cases.items():
                self.assertEqual(history.replay("unused", key, case, "a" * 40, "b" * 40), 10)
            self.assertEqual(run.call_count, 20)
