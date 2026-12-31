"""Static inert fixture/actual PEP503 lock evidence checks, no network/runtime."""
from pathlib import Path
import json
import tempfile
import tomllib
import unittest

import uv_https_mirror_reference as oracle


class UvPrivateHttpsMirror(unittest.TestCase):
    def test_typed_local_fixture_binds_existing_actual_raw_pair(self):
        captured=json.loads(oracle.CAPTURE.read_bytes())
        expected=oracle.pair_request(captured,oracle.FIXTURE)
        fixture=oracle.CAPTURE.with_name("uv_https_leaf_local_review.json")
        sealed=json.loads(fixture.read_bytes())
        self.assertEqual(sealed["request"],dict(revision="a"*40,review=expected))
        self.assertEqual(sealed["expected"],{"pyproject.toml":expected["candidate"]["manifest"],
                                             "uv.lock":expected["candidate"]["lock"]})

    def test_exact_six_inert_wheels_and_hash_bound_index(self):
        with tempfile.TemporaryDirectory() as temp:
            mirror=Path(temp)/"mirror"
            rows=oracle.mirror_files(mirror,oracle.FIXTURE)
            index=(mirror/"index.html").read_bytes()
            self.assertEqual(oracle.sha(index),
                             "b136751a5b5e8e474b1e4dbfb3e435d9d03a20122cd9a29d7a78d979703f2dba")
            self.assertEqual(index.count(b'<a href="'),6)
            names={row["filename"] for side in rows.values() for row in side}
            self.assertEqual({p.name for p in mirror.iterdir()},names|{"index.html","root.html"})
            for side in rows.values():
                for row in side:
                    data=(mirror/row["filename"]).read_bytes()
                    self.assertEqual(oracle.sha(data),row["sha256"])
                    self.assertEqual(len(data),row["size"])
                    self.assertIn(f'{oracle.ARTIFACTS}/{row["filename"]}#sha256={row["sha256"]}'.encode(),index)

    def test_fixed_actual_capture_has_exact_remote_hash_but_no_size_binding(self):
        raw=oracle.CAPTURE.read_bytes()
        self.assertEqual(oracle.sha(raw),oracle.CAPTURE_SHA)
        capture=json.loads(raw)
        self.assertEqual(capture["private_tls_preflight"],1)
        self.assertEqual(capture["untrusted_ca_hold"],1)
        self.assertEqual(capture["untrusted_ca_http_requests"],0)
        self.assertEqual(capture["installs"],0)
        self.assertEqual(capture["builds"],0)
        self.assertEqual(capture["external_registry_requests"],0)
        self.assertEqual(capture["authority"],oracle.REPO)
        self.assertEqual(capture["uv_binary_sha256"],oracle.UV_SHA)
        self.assertEqual(capture["index_sha256"],oracle.sha(capture["index"].encode()))
        self.assertEqual(capture["fixture_archive_paths"],[
            f"/packages/renovo_example_leaf-{v}-cp312-cp312-manylinux_2_17_x86_64.whl"
            for v in ("1.0.0","1.1.0")])
        for case,version in zip(capture["cases"],("1.0.0","1.1.0"),strict=True):
            self.assertFalse("/fixture/" in case["lock"] or "/tmp/" in case["lock"])
            lock=tomllib.loads(case["lock"])
            self.assertEqual((lock["version"],lock["revision"]),(1,5))
            leaf,=[item for item in lock["package"] if item["name"]==oracle.PACKAGE]
            self.assertEqual(leaf["version"],version)
            self.assertEqual(leaf["source"],{"registry":oracle.REPO})
            self.assertEqual(case["lock_hashes_bound"],3)
            self.assertEqual(case["lock_sizes_bound"],0)
            rows={row["filename"]:row for row in case["wheel_receipts"]}
            self.assertEqual(len(rows),3)
            for wheel in leaf["wheels"]:
                self.assertEqual(set(wheel),{"url","hash"})
                filename=wheel["url"].removeprefix(oracle.ARTIFACTS+"/")
                self.assertEqual(wheel["hash"],"sha256:"+rows[filename]["sha256"])
