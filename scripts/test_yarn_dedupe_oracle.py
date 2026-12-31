"""Check source-independent fixture construction and inert archive contents."""
import base64
import hashlib
import io
import json
import tarfile
import unittest

import yarn_dedupe_oracle as oracle


class YarnDedupeOracle(unittest.TestCase):
    def test_fixture_capture_and_receipt_contents(self):
        cases = list(oracle.fixtures())
        self.assertEqual(json.loads(oracle.CAPTURE.read_bytes()), {"cases": cases})
        self.assertEqual(sum(case["expected"] is not None for case in cases), 5)
        for case in cases:
            for row in case["input"]["trusted"]:
                blob = base64.b64decode(row["tgz_base64"], validate=True)
                self.assertEqual(row["integrity"], oracle.archive({
                    "package": row["package"], "version": row["version"],
                    "dependencies": row["dependencies"],
                })["integrity"])
                self.assertTrue(row["resolved"].endswith(
                    "#" + hashlib.sha1(blob, usedforsecurity=False).hexdigest()))
                with tarfile.open(fileobj=io.BytesIO(blob), mode="r:gz") as package:
                    member, = package.getmembers()
                    self.assertEqual(member.name, "package/package.json")
                    self.assertTrue(member.isfile())
                    body = json.load(package.extractfile(member))
                    self.assertEqual(body.pop("name"), row["package"])
                    self.assertEqual(body.pop("version"), row["version"])
                    self.assertEqual(body.pop("dependencies", {}), row["dependencies"])
                    self.assertFalse(body)
                self.assertTrue(row["peer_free"] and row["optional_free"] and row["script_free"])

    def test_manual_expected_projection_is_read_only_and_stable(self):
        expected_counts = {"partial": (1, 0), "collapse-identical-edges": (1, 1),
                           "highest": (1, 1), "scoped-zero": (1, 1), "no-op": (0, 0)}
        for case in oracle.fixtures():
            report = case["expected"]
            if report is None:
                self.assertIsNone(case["repeat"])
                continue
            self.assertEqual((report["moved_selectors"], report["removed_records"]),
                             expected_counts[case["name"]])
            self.assertEqual(report["manifest"], case["input"]["manifest"])
            self.assertEqual(report["lock"], case["repeat"]["lock"])
            self.assertEqual(len(case["repeat"]["trusted"]),
                             len(case["input"]["trusted"]) - report["removed_records"])
