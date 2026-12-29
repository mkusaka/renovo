import hashlib
import json
import unittest
from unittest.mock import patch
from shadow import audit, REVISION


class Shadow(unittest.TestCase):
    @patch("shadow.benchmark")
    @patch("shadow.subprocess.run")
    def test_limits_and_duplicate_diagnostics(self, run, bench):
        data = b"private"
        report = {"schema": 1, "groups": [], "warnings": ["private", "private"]}
        run.return_value.stdout = json.dumps(report).encode()
        bench.return_value = {"report_sha256": hashlib.sha256(run.return_value.stdout).hexdigest(),
                              "first": {"child_max_rss_kib": 200},
                              "repeated_peak_child_rss_kib": 100,
                              "repeated_median_wall_ns": 1000000}
        ref = dict(report, revision=REVISION, snapshot_sha256=hashlib.sha256(data).hexdigest(),
                   warnings=["private"])
        result = audit(data, ref, "renovo", 3, 199, 1)
        self.assertEqual(result["differences"], 1)
        self.assertEqual(result["warnings"], 2)
        self.assertTrue(result["over_budget"])
        self.assertNotIn("private", str(result))
        self.assertFalse(audit(data, ref, "renovo", 3, 200, 1)["over_budget"])
        with self.assertRaises(ValueError):
            audit(b"changed", ref, "renovo", 3, 200, 1)
        bench.return_value["report_sha256"] = "wrong"
        with self.assertRaises(ValueError):
            audit(data, ref, "renovo", 3, 200, 1)
