from pathlib import Path
import unittest
from coverage_gate import FLOORS, REQUIRED, measure, read_report, summarize


def entry(name, multiplier=1):
    return {"filename": name, "summary": {
        key: {"covered": floor * multiplier, "count": 100 * multiplier, "percent": 100.0}
        for key, floor in FLOORS.items()}}


class Coverage(unittest.TestCase):
    def test_only_production_counts_and_no_rounding(self):
        rows = [entry("src/planner.rs", 1000), entry("src/main.rs"), entry("tests/private-marker.rs")]
        rows.extend(entry(f"src/{name}.rs") for name in REQUIRED[2:])
        report = {"data": [{"files": rows}]}
        totals = measure(report, Path("src"))
        text, ok = summarize(totals)
        self.assertTrue(ok)
        self.assertNotIn("private-marker", text)
        self.assertEqual(totals["lines"][1], 100000 + 100 * (len(REQUIRED) - 1))
        for metric in FLOORS:
            rows[1]["summary"][metric]["covered"] -= 1
            self.assertFalse(summarize(measure(report, Path("src")))[1])
            rows[1]["summary"][metric]["covered"] += 1

    def test_missing_duplicate_or_inconsistent_data(self):
        complete = [entry(f"src/{name}.rs") for name in REQUIRED]
        for index in range(len(complete)):
            for replacement in ([], [complete[index]] * 2, [entry(complete[index]["filename"], 0)]):
                rows = complete[:index] + replacement + complete[index + 1:]
                with self.assertRaises(ValueError):
                    measure({"data": [{"files": rows}]}, Path("src"))
        for invalid in (True, -1, 101, 1.5):
            complete[0]["summary"]["functions"]["covered"] = invalid
            with self.assertRaises(ValueError):
                measure({"data": [{"files": complete}]}, Path("src"))

    def test_rejects_ambiguous_totals_before_aggregation(self):
        from tempfile import TemporaryDirectory
        with TemporaryDirectory() as folder:
            report = Path(folder) / "coverage.json"
            for raw in [b'{"data": [], "data": []}',
                        b'{"data":[{"files":[{"summary":{"lines":{"covered":0,"covered":10}}}]}]}']:
                report.write_bytes(raw)
                with self.assertRaises(ValueError):
                    read_report(report)
            report.write_bytes(b'{"data":[{"files":[]}]}')
            self.assertEqual(read_report(report), {"data": [{"files": []}]})
