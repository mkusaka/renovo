from copy import deepcopy
from unittest import TestCase
from unittest.mock import patch

from public_lifecycle import FIXTURES, REPOSITORY, SHAPE, identity_controls, load, observed, replay


class HistoricalLifecycle(TestCase):
    @staticmethod
    def pull():
        tip = {"repo": {"private": False, "full_name": REPOSITORY}, "sha": "a" * 40}
        return {**SHAPE, "number": 4, "merge_commit_sha": "c" * 40,
                "base": {**tip, "sha": "b" * 40}, "head": {**tip, "ref": "renovate/example"}}

    def test_offline_does_not_fetch(self):
        with patch("public_lifecycle.get", side_effect=AssertionError), \
             patch("public_lifecycle.public_gitlab.replay_status") as status, \
             patch("public_lifecycle.public_gitlab.replay") as gitlab, \
             patch("public_lifecycle.check") as inspect, patch("builtins.print"):
            replay("unused", False)
        gitlab.assert_called_once_with("unused")
        status.assert_called_once_with("unused")
        self.assertEqual([c.args[-1] for c in inspect.call_args_list],
                         ["checks_passed", "hold_changed", "hold_reviews",
                          "hold_pull_request", "hold_pull_request", "hold_pull_request",
                          "checks_passed", "checks_passed", "hold_pull_request"])

    def test_approval_identity_controls_are_isolated_from_the_historical_projection(self):
        snapshot = load((FIXTURES / "github-lifecycle.json").read_bytes())
        original = deepcopy(snapshot)
        cases = [case["observed"] for case, _ in identity_controls(snapshot)]
        self.assertEqual(snapshot, original)
        self.assertNotEqual(cases[0]["before"]["id"], cases[0]["after"]["id"])
        self.assertEqual(cases[1]["review_pages"][0][0]["user"]["type"], "Bot")
        for case, key in zip(cases[2:6], ("merged_by", "merged_at", "closed_at", "merge_commit_sha"),
                             strict=True):
            self.assertEqual(case["before"], case["after"])
            self.assertTrue(case["before"][key])
        self.assertNotIn("type", cases[-1]["review_pages"][0][0]["user"])
        for side in ("before", "after"):
            self.assertNotIn("id", cases[-1][side])
        for case in cases:
            self.assertEqual(case["runs"], original["observed"]["runs"])
            self.assertEqual(case["scope"], original["observed"]["scope"])
        snapshot["observed"]["after"]["id"] += 1
        with self.assertRaises(ValueError):
            list(identity_controls(snapshot))

    def test_checks_exact_history_and_terminal_empty_lists(self):
        pull = self.pull()
        runs = {"total_count": 0, "check_runs": []}
        with patch("public_lifecycle.get", side_effect=[pull, [], runs]) as get:
            self.assertEqual(observed(4, "c" * 40), (pull, [], runs))
        self.assertEqual([c.args[0] for c in get.call_args_list], [
            "/pulls/4", "/pulls/4/reviews?per_page=100&page=1",
            "/commits/" + "a" * 40 + "/check-runs?filter=latest&per_page=100&page=1"])
        for rows in [[{**pull, "number": 5}], [{**pull, "mergeable": False}],
                     [{**pull, "merge_commit_sha": "e" * 40}],
                     [{**pull, "head": {**pull["head"], "sha": "not-a-sha"}}],
                     [pull, [{}], runs], [pull, [], {**runs, "total_count": 1}]]:
            with patch("public_lifecycle.get", side_effect=rows), self.assertRaises(ValueError):
                observed(4, "c" * 40)
