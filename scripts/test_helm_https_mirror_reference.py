"""Static exact inert mirror archive and index checks (no TLS/Helm execution)."""
import base64
import io
import json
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

    def test_actual_pair_capture_matches_independent_index_archive_and_ordered_digest(self):
        """Check frozen actual bytes, not this Python build's compressed form."""
        path=Path(__file__).resolve().parents[1]/"tests"/"support"/"helm_https_pair.json"
        raw=path.read_bytes()
        self.assertEqual(oracle.sha(raw),
                         "7c8d9370d9b3fb1fddcd673665db5b62e6f19be025eed9d59c34d7860d102526")
        request=json.loads(raw)
        self.assertEqual(request["authority"],oracle.REPO)
        self.assertEqual(request["index"]["repository"],oracle.REPO)
        self.assertEqual(oracle.sha(request["index"]["text"].encode()),
                         request["index"]["sha256"])
        old=[oracle.row("fixture-a","1.0.0",oracle.REPO),
             oracle.row("fixture-b","2.0.1",oracle.REPO)]
        new=[oracle.row("fixture-a","1.1.0",oracle.REPO),old[1]]
        for side,rows in (("original",old),("candidate",new)):
            capture=request[side]
            for field in ("chart","lock"):
                self.assertEqual(oracle.sha(capture[field].encode()),capture[field+"_sha256"])
                self.assertNotIn("/tmp/",capture[field])
            self.assertIn("digest: "+oracle.digest(rows,rows)+"\n",capture["lock"])
        self.assertEqual(request["updates"],
                         [{"current":"1.0.0","next":"1.1.0","package":"fixture-a"}])
        self.assertEqual(request["trusted"][1]["old"],request["trusted"][1]["new"])
        distinct=set()
        for pair in request["trusted"]:
            for side in ("old","new"):
                receipt=pair[side]
                blob=base64.b64decode(receipt["tgz_base64"],validate=True)
                self.assertEqual(len(blob),receipt["size"])
                self.assertEqual(oracle.sha(blob),receipt["sha256"])
                self.assertIn(receipt["archive_url"],request["index"]["text"])
                self.assertIn(receipt["sha256"],request["index"]["text"])
                distinct.add(receipt["sha256"])
                name=receipt["chart_name"]
                version=receipt["version"]
                with tarfile.open(fileobj=io.BytesIO(blob),mode="r:gz") as tar:
                    self.assertEqual(tar.getnames(),[f"{name}/Chart.yaml"])
                    self.assertEqual(tar.extractfile(f"{name}/Chart.yaml").read(),
                                     f"apiVersion: v2\nname: {name}\nversion: {version}\n".encode())
        self.assertEqual(len(distinct),3)
