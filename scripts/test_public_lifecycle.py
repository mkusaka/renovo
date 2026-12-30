from unittest import TestCase
from unittest.mock import patch

from public_lifecycle import REPOSITORY, SHAPE, observed, replay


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
                         ["checks_passed", "hold_pull_request"])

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
