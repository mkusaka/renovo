"""Independently regenerate exact fixed ordinary lifecycle test data, SDK-free."""
import unittest

from nuget_ordinary_lifecycle_fixture import build, DEST


class FixedNugetLifecycleFixture(unittest.TestCase):
    def test_existing_fixed_actual_capture_receipts_regenerate(self):
        self.assertEqual(DEST.read_bytes(), build())


if __name__ == "__main__":
    unittest.main()
