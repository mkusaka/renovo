"""Static tests for the actual inert Helm runtime comparator."""
import gzip
import io
from pathlib import Path
import tarfile
import tempfile
import unittest

import helm_runtime_reference as probe


class HelmRuntimeFixture(unittest.TestCase):
    def test_independent_go_digest_vector_and_exact_lock_parse(self):
        rows=[probe.row("fixture-a","1.0.0","https://charts.example.invalid/stable"),
              probe.row("fixture-b","2.0.1","https://charts.example.invalid/stable")]
        digest=probe.digest(rows,rows)
        self.assertEqual(digest,"sha256:8992d54234999fba026cb2c1eeba2c021fc2fec3d128428c67a4c268dd920b5b")
        text=probe.lock_text(rows,digest)
        self.assertEqual(probe.parse_lock(text.encode()),(rows,digest))
        self.assertNotEqual(probe.digest(rows,rows[::-1]),digest)
        for damaged in (text.replace("  version: 1.0.0","  version: 1.0.0\n  version: 1.0.0"),
                        text.replace("  version: 1.0.0","  invalid: 1.0.0"),
                        text+"- name: extra\n  version: 1.0.0\n  repository: x\n"):
            with self.assertRaises(ValueError):
                probe.parse_lock(damaged.encode())

    def fixture_archive(self,path,name="fixture-leaf/Chart.yaml",symlink=False):
        raw=io.BytesIO()
        payload=b"apiVersion: v2\nname: fixture-leaf\nversion: 1.0.0\n"
        with tarfile.open(fileobj=raw,mode="w") as tar:
            entry=tarfile.TarInfo(name)
            if symlink:
                entry.type=tarfile.SYMTYPE
                entry.linkname="outside"
                tar.addfile(entry)
            else:
                entry.size=len(payload)
                tar.addfile(entry,io.BytesIO(payload))
        path.write_bytes(gzip.compress(raw.getvalue(),mtime=0))

    def test_inert_package_metadata_and_wrong_member_hold(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            archive=root/"fixture-leaf-1.0.0.tgz"
            self.fixture_archive(archive)
            self.assertEqual(probe.archived_chart(root,"1.0.0"),probe.sha(archive.read_bytes()))
            self.fixture_archive(archive,name="../outside")
            with self.assertRaises(ValueError):
                probe.archived_chart(root,"1.0.0")
            self.fixture_archive(archive,symlink=True)
            with self.assertRaises(ValueError):
                probe.archived_chart(root,"1.0.0")
            self.fixture_archive(archive)
            (root/"unknown").write_bytes(b"inert")
            with self.assertRaises(ValueError):
                probe.archived_chart(root,"1.0.0")
