import unittest

from compare import load
from swift_exact_pin_oracle import CAPTURE, fixtures, sha


class SwiftExactPinOracle(unittest.TestCase):
    def test_fixture_capture_and_review_rosters(self):
        cases = list(fixtures())
        self.assertEqual(load(CAPTURE.read_bytes()), {"cases": cases})
        self.assertEqual(len(cases), 9)
        self.assertEqual(sum(c["expected"] is not None for c in cases), 4)
        for case in cases:
            request=case["request"]
            self.assertEqual(request["source_sha256"], {p:sha(v) for p,v in request["files"].items()})
            self.assertEqual(len(request["trusted"]), len(request["group"]["updates"]))
            if case["expected"] is not None:
                self.assertEqual(request["replacement_sha256"], {p:sha(v) for p,v in case["expected"].items()})
                self.assertEqual(set(case["expected"]),set(request["files"]))
        self.assertEqual(len(cases[4]["reference"]),1)
        self.assertEqual(len(cases[5]["reference"]),3)


if __name__ == "__main__":
    unittest.main()
