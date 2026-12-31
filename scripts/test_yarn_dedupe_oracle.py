"""Check source-independent fixture construction and inert archive contents."""
import base64
import gzip
import hashlib
import io
import json
import tarfile
import unittest
from unittest.mock import patch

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

    def test_capture_is_independent_of_gzip_os_header(self):
        # Python 3.13+ emits 255 regardless of the platform, while gzip
        # compression with mtime=0 in Python 3.11/12 can emit 3. Neither
        # change alters the payload; the frozen receipt must keep its bytes.
        compress = gzip.compress

        def unknown_os(data, **options):
            blob = compress(data, **options)
            return blob[:9] + b"\xff" + blob[10:]

        with patch("yarn_dedupe_oracle.gzip.compress", side_effect=unknown_os):
            self.assertEqual(json.loads(oracle.CAPTURE.read_bytes()),
                             {"cases": list(oracle.fixtures())})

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
