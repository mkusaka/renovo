"""Verify strict metadata boundaries and raw policy precedence."""
import unittest

import public_abandonment_oracle as oracle


class AbandonmentOracle(unittest.TestCase):
    def test_pinned_defaults_and_local_overrides_have_distinct_precedence(self):
        package=dict(package_name="widget",dep_name="widget")
        self.assertEqual(oracle.expected_threshold(dict(id="root2"),package),oracle.YEAR)
        self.assertEqual(oracle.expected_threshold(dict(id="root-null"),package),oracle.YEAR)
        self.assertEqual(oracle.expected_threshold(dict(id="rule2"),package),2*oracle.YEAR)
        self.assertIsNone(oracle.expected_threshold(dict(id="default"),dict(package_name="@types/eslint",dep_name="@types/eslint")))
        self.assertIsNone(oracle.expected_threshold(dict(id="rule-null"),dict(package_name="lodash",dep_name="lodash")))
        self.assertEqual(oracle.expected_threshold(dict(id="alias-rule"),dict(package_name="lodash",dep_name="alias")),432_000_000)

    def test_strict_boundary_and_future_metadata_are_not_approvals(self):
        now=oracle.NOW
        threshold=oracle.YEAR
        self.assertEqual(oracle.decision(threshold,now-threshold,now,False)["status"],"not_abandoned")
        self.assertEqual(oracle.decision(threshold,now-threshold-1,now,True)["status"],"abandoned")
        self.assertEqual(oracle.decision(threshold,None,now,None)["status"],"missing_timestamp")
        self.assertEqual(oracle.decision(None,None,now,None)["status"],"disabled")
        future=oracle.decision(threshold,now+1,now,False)
        self.assertTrue(future["future_timestamp"])
        self.assertFalse(future["is_abandoned"])
        with self.assertRaises(ValueError):
            oracle.decision(threshold,now-threshold,now,True)


if __name__=="__main__":
    unittest.main()
