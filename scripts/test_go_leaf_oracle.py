"""Validate the independent Go module archive and explicit historical row fixtures."""
import io
import json
import unittest
import zipfile

import go_leaf_oracle as oracle


class GoLeafOracle(unittest.TestCase):
    def test_archive_full_names_and_independent_checksum(self):
        blob = oracle.archive(oracle.LEAF, oracle.NEW)
        self.assertEqual(blob, oracle.archive(oracle.LEAF, oracle.NEW))
        evidence = oracle.receipt(oracle.LEAF, oracle.NEW)
        with zipfile.ZipFile(io.BytesIO(blob)) as archive:
            entries = {name: archive.read(name) for name in archive.namelist()}
        self.assertEqual(oracle.hash1(entries), evidence["zip_sum"])
        self.assertEqual(oracle.hash1({"go.mod": entries[oracle.LEAF + "@" + oracle.NEW + "/go.mod"]}),
                         evidence["mod_sum"])
        self.assertNotEqual(evidence["zip_sum"], oracle.receipt(oracle.LEAF, oracle.OLD)["zip_sum"])
        self.assertEqual(evidence["mod_sum"], oracle.receipt(oracle.LEAF, oracle.OLD)["mod_sum"])

    def test_expected_history_and_complete_fixture_are_explicit(self):
        self.assertEqual(json.loads(oracle.CAPTURE.read_bytes()), oracle.fixture_document())
        for case in oracle.cases():
            old = case["payload"]["files"][case["lock"]].splitlines()
            after = case["expected"][case["lock"]].splitlines()
            self.assertTrue(set(old).issubset(after))
            self.assertEqual(len(set(after)), len(after))
            self.assertEqual(set(case["expected"]), set(case["payload"]["files"]))
        self.assertEqual(len(oracle.bad_evidence()), 4)
