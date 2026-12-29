import io
import json
from pathlib import Path
import tarfile
import unittest
from package import assemble, inventory


class Package(unittest.TestCase):
    lock = Path("Cargo.lock").read_text()

    def test_reproducible_files(self):
        args = (b"synthetic binary", self.lock, b"license", b"readme")
        blob = assemble(*args)
        self.assertEqual(blob, assemble(*args))
        with tarfile.open(fileobj=io.BytesIO(blob), mode="r:gz") as tar:
            self.assertEqual(tar.getnames(), ["renovo", "LICENSE", "README.md", "bom.cdx.json"])
            self.assertEqual(tar.getmember("renovo").mode, 0o755)
            self.assertTrue(all(i.isfile() and i.mtime == i.uid == i.gid == 0 for i in tar))
            bom = json.load(tar.extractfile("bom.cdx.json"))
            self.assertEqual(bom["metadata"]["component"]["name"], "renovo")
            self.assertGreater(len(bom["components"]), 0)

    def test_refuse_unexpected_origins_and_checksums(self):
        for changed in (self.lock.replace("registry+", "local+", 1),
                        self.lock.replace('checksum = "', 'checksum = "bad', 1)):
            with self.assertRaises(ValueError):
                inventory(changed)
