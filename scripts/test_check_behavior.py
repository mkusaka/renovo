import copy
import json
import unittest
from unittest.mock import patch

import check_behavior as behavior


class PreviewBehavior(unittest.TestCase):
    def setUp(self):
        self.expected = json.loads(behavior.BASELINE.read_bytes(), object_pairs_hook=behavior.unique)

    def test_corpus(self):
        actual = {path.relative_to(behavior.FIXTURES).as_posix(): {
            "input": behavior.digest(path.read_bytes()), "command": command
        } for command, path in behavior.cases()}
        self.assertGreaterEqual(len(actual), 21)
        self.assertEqual(actual.keys(), self.expected.keys())
        for key, entry in self.expected.items():
            self.assertRegex(entry.pop("output"), "^[0-9a-f]{64}$")
            self.assertEqual(actual[key], entry)

    @patch("check_behavior.observe")
    def test_reject_changed_or_incomplete_reports(self, observe):
        observe.return_value = copy.deepcopy(self.expected)
        self.assertEqual(behavior.verify("sample")["cases"], len(self.expected))
        observe.return_value["mixed.json"]["output"] = "0"*64
        with self.assertRaises(ValueError):
            behavior.verify("sample")
        del observe.return_value["mixed.json"]
        with self.assertRaises(ValueError):
            behavior.verify("sample")
