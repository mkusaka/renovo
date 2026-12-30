"""Hold historical SHA pins outside ordinary version and edit plans."""
import unittest
from unittest.mock import patch

import public_actions_history as history


class HistoricalPins(unittest.TestCase):
    def setUp(self):
        self.before = "".join(f" - uses: github/codeql-action/{step}@{'a' * 40} # v1.2.3\n"
                              for step in ("init", "analyze"))
        self.after = self.before.replace("a" * 40, "b" * 40).replace("v1.2.3", "v1.2.4")
        self.path = ".github/workflows/workflow-lint.yml"

    @patch.object(history, "invoke")
    def test_both_revisions_remain_pinned_even_with_new_tags(self, run):
        plan = dict(dependencies=0, groups=[], warnings=[])
        report = dict(schema=1, manifests=1, dependencies=0, custom_dependencies=0, groups=0, edits=0)
        run.side_effect = [[], plan, report] * 2
        history.check_pinned("cli", "work", self.path, self.before, self.after)
        self.assertEqual([call.args[3] for call in run.call_args_list], [self.before] * 3 + [self.after] * 3)
        self.assertEqual([call.args[5:] for call in run.call_args_list],
                         [("extract",), ("plan",), ("check-provider", "cli")] * 2)
        for call in run.call_args_list:
            self.assertEqual(call.args[4], {"github-tags:github/codeql-action": ["v1.2.3", "v1.2.4", "v999.0.0"]})
        run.side_effect = [[], plan, report, [], plan, dict(report, edits=1)]
        with self.assertRaises(ValueError):
            history.check_pinned("cli", "work", self.path, self.before, self.after)

    @patch.object(history, "invoke")
    def test_extra_edits_or_diverging_pins_reject_before_cli(self, run):
        for before, after in (
            (self.before + "# v1.2.3\n", self.after + "# v1.2.4\n"),
            (self.before, self.after.replace("b" * 40, "c" * 40, 1)),
            (self.before, self.after.replace("v1.2.4", "v1.2.3", 1)),
            (self.before, self.before),
        ):
            with self.assertRaises(ValueError):
                history.check_pinned("cli", "work", self.path, before, after)
        run.assert_not_called()
