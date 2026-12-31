"""Check independent expected root policy restrictions."""
import unittest

import root_lifecycle_policy_oracle as oracle


class RootPolicyOracle(unittest.TestCase):
    def test_reference_rows_validate_each_independent_flag(self):
        profile=oracle.SYNTHETIC[0]
        row=dict(dashboard=True,approval=False,concurrent=10,hourly=2)
        oracle.validate(profile,row)
        for bad in [dict(row,dashboard=False),dict(row,approval=True),
                    dict(row,concurrent=0),dict(row,hourly=0)]:
            with self.assertRaises(ValueError):
                oracle.validate(profile,bad)

    def test_zero_is_unbounded_and_positive_missing_usage_holds(self):
        unlimited=dict(dashboard=True,approval=False,concurrent=0,hourly=0)
        default=dict(dashboard=True,approval=False,concurrent=10,hourly=2)
        self.assertEqual(oracle.expectation(unlimited,(True,False,0,0),(10,None)),
                         dict(action="create",dashboard=True))
        self.assertEqual(oracle.expectation(default,(True,False,0,0),(0,None)),
                         dict(action="hold_quota",dashboard=True))
        self.assertEqual(oracle.expectation(unlimited,(True,False,1,1),(1,0)),
                         dict(action="hold_quota",dashboard=True))
        self.assertEqual(oracle.expectation(default,(False,False,3,3),(0,2)),
                         dict(action="hold_quota",dashboard=False))

    def test_independent_approval_and_visibility_do_not_authorize_each_other(self):
        no_dashboard=dict(dashboard=False,approval=False,concurrent=0,hourly=0)
        requires=dict(dashboard=True,approval=True,concurrent=0,hourly=0)
        self.assertIsNone(oracle.expectation(no_dashboard,(True,True,0,0),(0,0)))
        self.assertIsNone(oracle.expectation(requires,(False,False,0,0),(0,0)))
        self.assertEqual(oracle.expectation(requires,(True,False,0,0),(0,0)),
                         dict(action="request_approval",dashboard=True))
        self.assertEqual(oracle.expectation(requires,(True,False,0,0),(0,0),True),
                         dict(action="create",dashboard=True))


if __name__=="__main__":
    unittest.main()
