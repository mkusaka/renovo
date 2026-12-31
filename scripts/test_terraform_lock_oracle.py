"""Check the independent Terraform local mirror fixtures and all inert ZIP receipts."""
import base64
import hashlib
import io
import json
import unittest
import zipfile

import terraform_lock_oracle as oracle


class TerraformMirrorOracle(unittest.TestCase):
    def test_receipts_bind_both_archive_bytes_and_content_inventory(self):
        self.assertEqual(json.loads(oracle.CAPTURE.read_bytes()), oracle.fixture_document())
        for case in oracle.cases():
            for row in case["payload"]["trusted"]:
                packed = base64.b64decode(row["zip_base64"], validate=True)
                self.assertEqual(hashlib.sha256(packed).hexdigest(), row["zip_sha256"])
                with zipfile.ZipFile(io.BytesIO(packed)) as archive:
                    files = {file.filename: archive.read(file) for file in archive.infolist()}
                    self.assertTrue(all(file.external_attr >> 16 == 0o100644
                                        for file in archive.infolist()))
                contents = {name: base64.b64decode(data, validate=True)
                            for name, data in row["files_base64"].items()}
                self.assertEqual(files, contents)
                self.assertEqual(oracle.hash1(files), row["content_hash"])
                self.assertTrue(any(data.startswith(b"INERT fixture ") for data in files.values()))

    def test_platform_duplicate_hashes_do_not_reduce_the_required_roster(self):
        case = list(oracle.cases())[2]
        payload = case["payload"]
        alpha = [row for row in payload["trusted"]
                 if row["package"] == oracle.ALPHA and row["version"] == "1.2.0"]
        self.assertEqual(len(alpha), 2)
        self.assertEqual({row["platform"] for row in alpha}, set(oracle.LINUX))
        self.assertEqual(len({row["content_hash"] for row in alpha}), 1)
        self.assertEqual(payload["files"][case["lock"]].count(alpha[0]["content_hash"]), 1)
        self.assertEqual(len(oracle.bad_evidence()), 4)
