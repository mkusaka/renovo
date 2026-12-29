"""Offline integrity checks for Cargo self-host reference data."""
import unittest
from cargo_oracle import REFERENCE, SNAPSHOT, validate, translate
from compare import load


class CargoCapture(unittest.TestCase):
    def test_branch_partition_keeps_minor_and_three_major_lines(self):
        report = load(REFERENCE.read_bytes())
        validate(SNAPSHOT.read_bytes(), report)
        self.assertEqual(len(report["observed"]), 14)
        self.assertEqual({item["packageFile"] for item in report["observed"]},
                         {"Cargo.toml", "fuzz/Cargo.toml"})
        self.assertNotIn("renovo", [item["depName"] for item in report["observed"]])
        values = {g["branch"]: sorted(u["next"] for u in g["updates"]) for g in report["groups"]}
        self.assertEqual(values, {
            "renovate/self": ["0.5", "0.5"],
            "renovate/major-1-self": ["1.0", "1.0"],
            "renovate/major-2-self": ["2", "2", "2.0", "2.0"],
            "renovate/major-3-self": ["3", "3"],
        })

    def test_reject_invalid_identity_or_lock_binding(self):
        data = SNAPSHOT.read_bytes()
        report = load(REFERENCE.read_bytes())
        report["observed"][0]["locked"] = "0.0.0"
        with self.assertRaises(ValueError):
            validate(data, report)
        report["groups"][0]["branch"] = "renovate/unexpected"
        with self.assertRaises(KeyError):
            translate(data, report)
