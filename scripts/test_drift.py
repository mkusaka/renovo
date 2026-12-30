import contextlib
import io
import unittest
from unittest.mock import patch
import drift


class Drift(unittest.TestCase):
    def test_dependency_only_delta_recommends_replay_without_untrusted_paths(self):
        old = {"package.json": "1", ".nvmrc": "2", "patches": "3"}
        new = {"package.json": "2", "pnpm-lock.yaml": "4", "patches": "3",
               "package.json\nprivate": "5", "nested/.npmrc": "6"}
        head = io.BytesIO(b'{"sha":"' + b'e' * 40 + b'"}')
        with patch.object(drift, "urlopen", return_value=head), \
                patch.object(drift, "tree", side_effect=[old, new]), \
                patch.object(drift, "reviewed", return_value={}), \
                patch.object(drift, "inventory", return_value={}), \
                contextlib.redirect_stdout(io.StringIO()) as output:
            drift.report()
        report = output.getvalue()
        for label in ("removed `.nvmrc`", "modified `package.json`", "added `pnpm-lock.yaml`",
                      "--compare " + "e" * 40):
            self.assertIn(label, report)
        for name in ("private", ".npmrc", "patches"):
            self.assertNotIn(name, report)
        self.assertEqual(list(drift.reference_delta(old, old)), [])

    def test_delta_reveals_counts_only(self):
        result = drift.summarize({"manager/a": "1", "platform/b": "1", "lib/util": "1"},
                                 {"manager/a": "2", "manager/c": "3", "lib/util": "1"})
        self.assertEqual(result, {("manager", "modified"): 1, ("manager", "added"): 1,
                                  ("platform", "removed"): 1})
        self.assertEqual(drift.summarize({}, {}), {})

    def test_untrusted_revision_cannot_enter_the_summary(self):
        with patch.object(drift, "urlopen", return_value=io.BytesIO(b'{"sha":"invalid"}')), \
                patch.object(drift, "tree") as read, contextlib.redirect_stdout(io.StringIO()) as output:
            with self.assertRaises(ValueError):
                drift.report()
            read.assert_not_called()
            self.assertEqual(output.getvalue(), "")

    def test_invalid_baseline_never_reaches_head_tree_or_summary(self):
        head = io.BytesIO(b'{"sha":"' + b'e' * 40 + b'"}')
        with patch.object(drift, "urlopen", return_value=head), \
                patch.object(drift, "tree", return_value={"lib": "1" * 40}) as read, \
                patch.object(drift, "reviewed", side_effect=ValueError) as checked, \
                contextlib.redirect_stdout(io.StringIO()) as output, self.assertRaises(ValueError):
            drift.report()
        read.assert_called_once_with(drift.REVISION)
        checked.assert_called_once_with(read.return_value)
        self.assertEqual(output.getvalue(), "")

    def test_counts_paths_separately_from_nested_tree_changes(self):
        old = {"lib/modules": "1", "lib/modules/private/index.ts": "1",
               "lib/__tests__/helper.ts": "1", "README.md": "1"}
        new = {"lib/modules": "2", "lib/modules/private/index.ts": "2",
               "lib/hidden.spec.ts": "2", "lib/options.ts": "2", "outside.ts": "1"}
        counts = drift.file_delta(old, new)
        self.assertEqual(counts, {("tests", "removed"): 1, ("tests", "added"): 1,
                                  ("other", "added"): 1, ("other", "modified"): 1})
        self.assertNotIn("private", repr(counts))
        self.assertFalse(drift.file_delta(old, old))

    def test_changed_roots_classified_by_kind_and_exact_fixture_name(self):
        old = {"manager/npm": "1", "manager/hidden": "2", "datasource/npm": "3",
               "manager/custom.jsonata": "4", "lib/workers": "1", "platform/x": "1"}
        new = {"manager/npm": "7", "datasource/npm": "4", "manager/custom.jsonata": "4",
               "datasource/new": "1", "manager/NPM": "2", "lib/workers": "5"}
        contracts = {"Manager": {"npm"}, "Datasource": {"new"}}
        self.assertEqual(drift.exposure(old, new, contracts), {
            ("manager", True, "modified"): 1, ("manager", False, "removed"): 1,
            ("manager", False, "added"): 1, ("datasource", False, "modified"): 1,
            ("datasource", True, "added"): 1,
        })
        with patch.object(drift, "fixture_ids", return_value=contracts):
            report = drift.render_exposure(old, new)
        self.assertIn("| manager | no | 1 | 1 | 0 |", report)
        self.assertNotIn("hidden", report)
        self.assertNotIn("npm", report)

    def test_duplicate_or_zero_head_never_fetches_a_tree(self):
        for raw in [b'{"sha":"' + b'a' * 40 + b'","sha":"' + b'b' * 40 + b'"}',
                    b'{"sha":"' + b'0' * 40 + b'"}']:
            with patch.object(drift, "urlopen", return_value=io.BytesIO(raw)), \
                    patch.object(drift, "tree") as read, self.assertRaises(ValueError):
                drift.report()
            read.assert_not_called()
