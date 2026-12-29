from pathlib import Path
import unittest
from coverage_gate import FLOORS, measure, summarize


def entry(name, multiplier=1):
    return {"filename": name, "summary": {
        key: {"covered": floor * multiplier, "count": 100 * multiplier, "percent": 100.0}
        for key, floor in FLOORS.items()}}


class Coverage(unittest.TestCase):
    def test_only_production_counts_and_no_rounding(self):
        rows = [entry("src/planner.rs", 1000), entry("src/main.rs"), entry("tests/private-marker.rs")]
        report = {"data": [{"files": rows}]}
        totals = measure(report, Path("src"))
        text, ok = summarize(totals)
        self.assertTrue(ok)
        self.assertNotIn("private-marker", text)
        self.assertEqual(totals["lines"][1], 100100)
        for metric in FLOORS:
            rows[1]["summary"][metric]["covered"] -= 1
            self.assertFalse(summarize(measure(report, Path("src")))[1])
            rows[1]["summary"][metric]["covered"] += 1

    def test_missing_duplicate_or_inconsistent_data(self):
        lib, main = entry("src/planner.rs"), entry("src/main.rs")
        for rows in [[], [lib], [main], [lib, main, lib], [entry("src/planner.rs",0), entry("src/main.rs",0)]]:
            with self.assertRaises(ValueError):
                measure({"data":[{"files":rows}]}, Path("src"))
        for invalid in (True, -1, 101, 1.5):
            main["summary"]["functions"]["covered"] = invalid
            with self.assertRaises(ValueError):
                measure({"data":[{"files":[main,lib]}]}, Path("src"))
