"""Static checks for the actual fixed local uv two-record capture."""
import hashlib
import tempfile
import tomllib
import unittest
from unittest.mock import patch
import subprocess
from pathlib import Path

from compare import load
import uv_leaf_schema_reference as oracle


class UvLeafCapture(unittest.TestCase):
    def test_raw_capture_identity_and_external_mirror_no_hash_boundary(self):
        raw=oracle.CAPTURE.read_bytes()
        self.assertEqual(hashlib.sha256(raw).hexdigest(),oracle.CAPTURE_SHA)
        capture=load(raw)
        self.assertEqual(capture["uv_version"],oracle.VERSION)
        self.assertEqual(capture["locked_repeats"],2)
        self.assertEqual(capture["stale_locked_hold"],1)
        self.assertEqual(capture["installs"],0)
        self.assertEqual(capture["builds"],0)
        self.assertEqual(len(capture["cases"]),2)
        for value,case in zip(("1.0.0","1.1.0"),capture["cases"],strict=True):
            project=tomllib.loads(case["manifest"])
            lock=tomllib.loads(case["lock"])
            self.assertEqual(project["project"]["dependencies"],[f"{oracle.PACKAGE}=={value}"])
            self.assertEqual(lock["version"],1)
            self.assertEqual(lock["revision"],5)
            self.assertEqual(lock["requires-python"],"==3.12.*")
            root,leaf=lock["package"]
            self.assertEqual(root["source"],{"virtual":"."})
            self.assertEqual(root["metadata"]["requires-dist"],
                             [{"name":oracle.PACKAGE,"specifier":f"=={value}"}])
            self.assertEqual(leaf["source"],{"registry":"../mirror"})
            self.assertEqual(leaf["version"],value)
            self.assertTrue(all(set(row)=={"path"} for row in leaf["wheels"]))
            self.assertEqual({row["path"] for row in leaf["wheels"]},
                             {row["filename"] for row in case["wheel_receipts"]})
            self.assertEqual(len(leaf["wheels"]),3)

    def test_fixed_inert_wheel_bytes_match_all_receipts(self):
        with tempfile.TemporaryDirectory() as tmp:
            mirror=Path(tmp)
            receipts=oracle.records(oracle.FIXTURE.read_bytes(),mirror)
            capture=load(oracle.CAPTURE.read_bytes())
            for case in capture["cases"]:
                self.assertEqual(receipts[case["side"]],case["wheel_receipts"])
                for row in receipts[case["side"]]:
                    blob=(mirror/row["filename"]).read_bytes()
                    self.assertEqual(len(blob),row["size"])
                    self.assertEqual(hashlib.sha256(blob).hexdigest(),row["sha256"])
            self.assertEqual(len(list(mirror.iterdir())),6)

    def test_wrong_fixture_hash_never_materializes_wheels(self):
        with tempfile.TemporaryDirectory() as tmp:
            mirror=Path(tmp)
            with self.assertRaises(ValueError):
                oracle.records(oracle.FIXTURE.read_bytes()+b" ",mirror)
            self.assertFalse(list(mirror.iterdir()))

    def test_host_preflight_failure_has_fixed_reason_and_no_fallback(self):
        command=["/usr/bin/unshare","-Urn","--","/fixture/uv"]
        env={"PATH":"/usr/bin:/bin"}
        with patch.object(oracle.subprocess,"run") as run:
            cases=[
                (1,b"unshare: unshare failed: Operation not permitted", "namespace_unavailable"),
                (126,b"unshare: failed to execute /fixture/uv: No such file", "runtime_launch_unavailable"),
                (1,b"unshare: unexpected result", "namespace_launcher_failed"),
                (7,b"suppressed arbitrary stderr value", "unclassified"),
            ]
            for status,stderr,reason in cases:
                run.reset_mock()
                run.return_value=subprocess.CompletedProcess(command,status,b"",stderr)
                with self.assertRaisesRegex(RuntimeError,rf"uv schema ordinary preflight: {reason}, status={status}$"):
                    oracle.preflight_version(command,Path("/fixture"),env)
                run.assert_called_once_with(command+["--version"],cwd=Path("/fixture"),env=env,
                                            capture_output=True,input=b"",timeout=10,check=False)
            run.reset_mock()
            run.return_value=subprocess.CompletedProcess(command,0,b"uv 0.13.15\n",b"")
            self.assertEqual(oracle.preflight_version(command,Path("/fixture"),env),oracle.VERSION)
            run.assert_called_once()
