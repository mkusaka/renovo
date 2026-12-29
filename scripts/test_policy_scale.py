import json
import unittest

from policy_scale import verify_groups


class PolicyScaleTest(unittest.TestCase):
    def setUp(self):
        self.report = dict(schema=1, dependencies=4, warnings=[], groups=[
            dict(name=name, jobs=[dict(workspace=".", manager="npm", updates=[
                dict(dep=dict(name=f"dep-{i}"), next="1.1.0") for i in ids
            ])]) for name, ids in (("even", [2, 0]), ("odd", [1, 3]))
        ])

    def check(self):
        verify_groups(json.dumps(self.report).encode(), 4)

    def test_accepts_unordered_assignments(self):
        self.report["groups"].reverse()
        self.check()

    def test_rejects_duplicate(self):
        self.report["groups"][0]["jobs"][0]["updates"][1]["dep"]["name"] = "dep-2"
        with self.assertRaises(ValueError):
            self.check()

    def test_rejects_swapped_groups(self):
        even, odd = self.report["groups"]
        even["jobs"], odd["jobs"] = odd["jobs"], even["jobs"]
        with self.assertRaises(ValueError):
            self.check()

    def test_rejects_empty_group(self):
        self.report["groups"][1]["jobs"][0]["updates"].clear()
        with self.assertRaises(ValueError):
            self.check()
