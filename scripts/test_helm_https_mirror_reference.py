"""Static exact inert mirror archive and index checks (no TLS/Helm execution)."""
import io
from pathlib import Path
import tarfile
import tempfile
import unittest

import helm_https_mirror_reference as oracle


class HelmSyntheticMirror(unittest.TestCase):
    def test_deterministic_inert_chart_and_distinct_negative_archive(self):
        blob=oracle.inert_chart("fixture-a","1.1.0")
        self.assertEqual(blob,oracle.inert_chart("fixture-a","1.1.0"))
        self.assertNotEqual(oracle.sha(blob),
                            oracle.sha(oracle.inert_chart("fixture-a","1.1.0",different=True)))
        self.assertNotEqual(oracle.sha(blob),
                            oracle.sha(oracle.inert_chart("fixture-a","1.0.0")))
        with tarfile.open(fileobj=io.BytesIO(blob),mode="r:gz") as tar:
            names=tar.getnames()
            self.assertEqual(names,["fixture-a/Chart.yaml"])
            self.assertEqual(tar.extractfile(names[0]).read(),
                             b"apiVersion: v2\nname: fixture-a\nversion: 1.1.0\n")

    def test_exact_repo_index_and_private_served_archive_roster(self):
        with tempfile.TemporaryDirectory() as tmp:
            mirror=Path(tmp)/"mirror"
            oracle.mirror_files(mirror)
            self.assertEqual({p.name for p in mirror.iterdir()},
                {"index.yaml","fixture-a-1.1.0.tgz","fixture-a-1.0.0.tgz",
                 "fixture-b-2.0.1.tgz","wrong-hash.tgz"})
            index=(mirror/"index.yaml").read_text()
            for filename in ("fixture-a-1.1.0.tgz","fixture-a-1.0.0.tgz","fixture-b-2.0.1.tgz"):
                self.assertIn(f"{oracle.REPO}/{filename}",index)
                self.assertIn(oracle.sha((mirror/filename).read_bytes()),index)
            self.assertNotIn("wrong-hash",index)
            self.assertNotIn(oracle.sha((mirror/"wrong-hash.tgz").read_bytes()),index)
