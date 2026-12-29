import contextlib
import io
import unittest
from unittest.mock import patch
import drift


class Drift(unittest.TestCase):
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
