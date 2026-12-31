import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

import ecosystem_literal_more_oracle as oracle


class LiteralLocations(unittest.TestCase):
    def test_reference_case_location_without_output(self):
        rows = [[sorted(row[-1]), int(not row[-2])] for row in oracle.rows()]
        rows[11] = ["untrusted label", 0]
        completed = subprocess.CompletedProcess([], 0, json.dumps({"rows":rows}).encode(), b"")
        with patch.object(oracle, "verify"), patch.object(oracle.subprocess, "run", return_value=completed):
            with self.assertRaises(oracle.ComparisonError) as failure:
                oracle.capture(Path("."))
        self.assertEqual((failure.exception.phase,failure.exception.case),(1,12))
        self.assertNotIn("untrusted label",str(failure.exception))

    def test_native_reports_numeric_case_on_nonzero(self):
        with patch.object(oracle.subprocess, "run", side_effect=subprocess.CalledProcessError(1,["private"])):
            with self.assertRaises(oracle.ComparisonError) as failure:
                oracle.replay(Path("renovo"))
        self.assertEqual((failure.exception.phase,failure.exception.case),(2,1))
        self.assertNotIn("private",str(failure.exception))


if __name__ == "__main__":
    unittest.main()
