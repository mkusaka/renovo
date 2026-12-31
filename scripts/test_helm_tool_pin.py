"""Static checks for the fixed official Helm archive extraction boundary."""
import tempfile
import unittest
from pathlib import Path

import helm_tool_pin as tool


class HelmToolPin(unittest.TestCase):
    def test_exact_member_pin(self):
        self.assertEqual(tool.SIZE,18019607)
        self.assertEqual(len(tool.FILES),3)
        self.assertEqual(sum(size for size,_,_ in tool.FILES.values()),tool.EXPANDED)
        self.assertEqual(tool.FILES["linux-amd64/helm"][0],60211384)
        for name,(size,digest,mode) in tool.FILES.items():
            self.assertTrue(name.startswith("linux-amd64/"))
            self.assertGreater(size,0)
            self.assertRegex(digest,r"^[0-9a-f]{64}$")
            self.assertIn(mode,(0o644,0o755))

    def test_invalid_or_symlink_archive_never_creates_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            archive=root/"inexact.tar.gz"
            archive.write_bytes(b"inexact")
            with self.assertRaises(ValueError):
                tool.extract(archive,root/"tool")
            self.assertFalse((root/"tool").exists())
            alias=root/"alias.tar.gz"
            alias.symlink_to(archive)
            with self.assertRaises(ValueError):
                tool.extract(alias,root/"tool")
            self.assertFalse((root/"tool").exists())

    def test_existing_output_cannot_be_overwritten(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            archive=root/"inexact.tar.gz"
            archive.write_bytes(b"inexact")
            target=root/"tool"
            target.mkdir()
            (target/"helm").write_bytes(b"existing")
            with self.assertRaises(ValueError):
                tool.extract(archive,target)
            self.assertEqual((target/"helm").read_bytes(),b"existing")
