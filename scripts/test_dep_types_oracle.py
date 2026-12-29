"""Offline npm dependency type evidence and branch membership checks."""
import unittest

import dep_types_oracle as oracle


class DepTypes(unittest.TestCase):
    def setUp(self):
        self.data = oracle.SNAPSHOT.read_bytes()
        self.report = oracle.load(oracle.REFERENCE.read_bytes())

    def test_branch_membership_across_orders(self):
        inputs = oracle.validate(self.data, self.report)
        self.assertNotEqual(inputs["primary"], inputs["reversed"])
        for case, sizes in [("primary", {"development": 2, "runtime": 4, "tools": 2}),
                            ("reversed", {"runtime": 6, "tools": 2})]:
            report = self.report[case]
            self.assertEqual(len(report["types"]), 10)
            self.assertEqual({g["name"]: len(g["updates"]) for g in report["groups"]}, sizes)
            self.assertEqual(sum(not d["enabled"] for d in report["types"]), 2)

    def test_unreviewed_snapshot_never_runs_node(self):
        with self.assertRaises(ValueError):
            oracle.capture(None, self.data + b" ")

    def test_reversed_rules_are_bound_to_their_own_snapshot(self):
        self.report["reversed"]["snapshot_sha256"] = self.report["primary"]["snapshot_sha256"]
        with self.assertRaises(ValueError):
            oracle.validate(self.data, self.report)

    def test_scope_or_alias_changes_are_detected(self):
        for key, value in [("depName", "alias"), ("packageName", "alias"),
                           ("depType", "dependencies"), ("enabled", False)]:
            case = oracle.load(oracle.REFERENCE.read_bytes())
            dep = next(d for d in case["primary"]["types"] if d["depType"] == "devDependencies")
            dep[key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                oracle.validate(self.data, case)

    def test_equal_sized_groups_cannot_trade_members(self):
        groups = {g["name"]: g["updates"] for g in self.report["primary"]["groups"]}
        tools, dev = groups["tools"], groups["development"]
        tools[0], dev[0] = dev[0], tools[0]
        with self.assertRaises(ValueError):
            oracle.validate(self.data, self.report)

    def test_warnings_fail_the_capture(self):
        self.report["reversed"]["warnings"].append("unexpected")
        with self.assertRaises(ValueError):
            oracle.validate(self.data, self.report)


if __name__ == "__main__":
    unittest.main()
