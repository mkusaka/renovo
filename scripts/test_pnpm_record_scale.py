"""The scale payload tests the maximum reviewed owner inventory."""
import json
import unittest

import pnpm_record_scale as scale


class RecordScale(unittest.TestCase):
    def test_exact_owner_cohort_and_output_count(self):
        for divergent in (False, True):
            request,expected=scale.fixture(divergent)
            self.assertEqual(len(request["files"]),66)
            self.assertEqual(len(request["archives"]),4)
            self.assertEqual(len(request["group"]["updates"]),128 if divergent else 256)
            self.assertEqual(len(expected),33 if divergent else 65)
            self.assertEqual(len(request["trusted"]),len(request["group"]["updates"]))
            untouched=set(request["files"])-set(expected)-{scale.ROSTER}
            self.assertEqual(len(untouched),32 if divergent else 0)
            for name in scale.NAMES:
                self.assertIn(f"{name}@{scale.NEW}:",expected[scale.LOCK])
                self.assertNotIn(f"{name}@{scale.OLD}:",expected[scale.LOCK])
                if divergent:
                    self.assertIn(f"{name}@{scale.ALT}:",expected[scale.LOCK])
            self.assertEqual(request["files"][scale.ROSTER],
                             "packages:\n"+"".join(f"  - apps/member-{i:02d}\n" for i in range(64)))
            self.assertEqual(json.dumps(request),json.dumps(scale.fixture(divergent)[0]))

    def test_invalid_roster_size_or_type_refused(self):
        for count in (0,1,3,65,True):
            with self.assertRaises(ValueError):
                scale.fixture(True,count)
