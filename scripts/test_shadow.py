import hashlib
import json
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from shadow import audit, REVISION


class Shadow(unittest.TestCase):
    @unittest.skipUnless(sys.platform == "linux", "Linux accounting")
    def test_each_planner_report_is_bounded_before_parsing(self):
        data = b"private"
        report = {"schema": 1, "groups": [], "warnings": []}
        output = json.dumps(report)
        ref = dict(report, revision=REVISION, snapshot_sha256=hashlib.sha256(data).hexdigest())
        with TemporaryDirectory() as work, patch("shadow.OUTPUT_LIMIT", len(output)):
            binary = Path(work) / "planner"
            count = binary.with_suffix(".calls")
            for extra_at in (0, 1, 2, 3):
                with self.subTest(extra_at=extra_at):
                    count.write_text("0")
                    binary.write_text(
                        '#!/bin/sh\n'
                        'read n < "$0.calls"\n'
                        'n=$((n + 1))\n'
                        'echo "$n" > "$0.calls"\n'
                        f"printf '%s' '{output}'\n"
                        f'if [ "$n" = "{extra_at}" ]; then printf " "; fi\n'
                    )
                    binary.chmod(0o700)
                    if extra_at:
                        with self.assertRaisesRegex(ValueError, "output exceeds limit"):
                            audit(data, ref, str(binary), 1, 999999, 999999)
                        self.assertEqual(int(count.read_text()), extra_at)
                    else:
                        result = audit(data, ref, str(binary), 1, 999999, 999999)
                        self.assertEqual(result["differences"], 0)
                        self.assertGreaterEqual(result["peak_rss_kib"], 0)
                        self.assertEqual(int(count.read_text()), 3)

    @patch("shadow.benchmark")
    @patch("shadow.run_plan")
    def test_limits_and_duplicate_diagnostics(self, run, bench):
        data = b"private"
        report = {"schema": 1, "groups": [], "warnings": ["private", "private"]}
        output = json.dumps(report).encode()
        run.return_value = {"child_max_rss_kib": 100}, output
        bench.return_value = {"report_sha256": hashlib.sha256(output).hexdigest(),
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
        run.return_value = {"child_max_rss_kib": 201}, output
        validation_peak = audit(data, ref, "renovo", 3, 200, 1)
        self.assertTrue(validation_peak["over_budget"])
        self.assertEqual(validation_peak["peak_rss_kib"], 201)
        with self.assertRaises(ValueError):
            audit(b"changed", ref, "renovo", 3, 200, 1)
        bench.return_value["report_sha256"] = "wrong"
        with self.assertRaises(ValueError):
            audit(data, ref, "renovo", 3, 200, 1)
