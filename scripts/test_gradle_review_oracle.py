from copy import deepcopy
import unittest

from gradle_review_oracle import NOW, datetime_from_feed, expected, stamp


class GradleReviewOracleTests(unittest.TestCase):
    def test_date_offsets_and_boundaries(self):
        for offset in [-240, 0, 120, 660]:
            self.assertEqual(datetime_from_feed(stamp(NOW - 100, offset)), ("parsed", NOW - 100))
        self.assertEqual(datetime_from_feed(stamp(NOW + 86400)), ("out_of_window", None))
        self.assertEqual(datetime_from_feed("20260230000000+0000"), ("unsupported", None))
        self.assertEqual(datetime_from_feed(None), ("missing", None))

    def test_stale_response_changes_review_not_source_minimum_age(self):
        scenario = dict(current="8.5.0", releases=[
            dict(version="8.5.0"), dict(version="8.5.1", buildTime=stamp(NOW - 100))
        ], observed=NOW-60, max_age=60, age=90, buffer=10, required=True, ignore=True)
        source = dict(current=[dict(version="8.5.0", deprecated=False, stable=True)],
                      releases=[
                          dict(version="8.5.0", epoch=None, deprecated=False),
                          dict(version="8.5.1", epoch=NOW-100, deprecated=False)
                      ], candidates=[dict(version="8.5.1", isPending=False, hasTimestamp=True)])
        fresh = expected(scenario, source)
        stale = expected(dict(scenario, observed=NOW-61), source)
        self.assertTrue(fresh["rows"][1]["reviewed_eligible"])
        self.assertFalse(stale["rows"][1]["reviewed_eligible"])
        self.assertEqual(fresh["rows"][1]["status"], stale["rows"][1]["status"])
        incorrect = deepcopy(source)
        incorrect["releases"][1]["epoch"] += 1
        with self.assertRaises(ValueError):
            expected(scenario, incorrect)


if __name__ == "__main__":
    unittest.main()
