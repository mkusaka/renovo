"""Portable receipt replay of the frozen Cargo lock-only source witness."""
import base64
import copy
import json
from pathlib import Path
import unittest

import cargo_lock_only_caret_reference as oracle


class CargoLockOnlyCaretReference(unittest.TestCase):
    def test_captured_receipts_match_exact_old_new_bytes(self):
        support = Path(__file__).resolve().parent.parent / "tests/support"
        original = json.loads((support / "cargo_lock_only_caret.json").read_bytes())
        reviewed = json.loads((support / "cargo_lock_only_caret_review.json").read_bytes())
        before = copy.deepcopy(original)
        self.assertEqual(oracle.reviewed_request(original), reviewed["request"])
        self.assertEqual(original, before)
        self.assertEqual(original["expected"], reviewed["expected"])
        target, = reviewed["request"]["trusted"]
        old, = reviewed["request"]["old_archives"]
        self.assertEqual(oracle.receipt_bytes("1.0.0"), base64.b64decode(old["crate_base64"], validate=True))
        self.assertEqual(oracle.receipt_bytes("1.1.0"), base64.b64decode(target["crate_base64"], validate=True))
        self.assertEqual(oracle.sha(oracle.receipt_bytes("1.0.0")), old["checksum"])
        self.assertEqual(old["checksum"], target["previous_checksum"])
        self.assertEqual(oracle.sha(oracle.receipt_bytes("1.1.0")), target["checksum"])
        self.assertNotEqual(old["checksum"], target["checksum"])


if __name__ == "__main__":
    unittest.main()
