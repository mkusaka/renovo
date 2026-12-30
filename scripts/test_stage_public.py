import hashlib
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from stage_public import fetch, inventory, plan, stage


class PublicStaging(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.destination = self.root / "snapshot"
        self.data = b"manifest\r\n"
        self.key = Path("corpus/project/file")
        self.inputs = {self.key: ("fixture", hashlib.sha256(self.data).hexdigest())}

    def test_no_overwrite_or_partial_output(self):
        with self.assertRaises(ValueError):
            stage(self.destination, self.inputs, lambda _: b"different")
        self.assertEqual(list(self.root.iterdir()), [])
        stage(self.destination, self.inputs, lambda _: self.data)
        with self.assertRaises(ValueError):
            stage(self.destination, self.inputs, lambda _: self.fail())
        self.assertEqual((self.destination / self.key).read_bytes(), self.data)

    def test_reject_traversal_before_reading(self):
        for key in [Path("../bad"), self.root / "bad"]:
            with self.assertRaises(ValueError):
                stage(self.destination, {key: self.inputs[self.key]}, lambda _: self.fail())

    @patch("stage_public.subprocess.run")
    def test_no_credentials_or_redirects(self, run):
        run.return_value.stdout = b"data302"
        with self.assertRaises(ValueError):
            fetch("https://raw.githubusercontent.com/mkusaka/example")
        self.assertNotIn("--location", run.call_args.args[0])
        self.assertTrue(set(run.call_args.kwargs["env"]) <= {"https_proxy", "HTTPS_PROXY", "SSL_CERT_FILE"})

    def test_complete_set(self):
        paths = plan(inventory("refs"))
        self.assertEqual(sum(key.parts[0] == "corpus" for key in paths), 54)
        self.assertEqual(sum(key.parts[0] == "npm" for key in paths), 9)
        name = "currdir-mcp-server"
        before = inventory("npm-graph")[name]["before_rename"]
        url, digest = paths[Path("npm/currdir-mcp-server-before-rename/package.json")]
        self.assertEqual(url, f"https://raw.githubusercontent.com/mkusaka/{name}/{before['commit']}/package.json")
        self.assertEqual(digest, before["files"]["package.json"])
        self.assertEqual(paths[Path("npm/currdir-mcp-server/package-lock.json")][1],
                         before["files"]["package-lock.json"])
        url, digest = paths[Path("corpus/modi-pr97-after/go.mod")]
        self.assertTrue(url.endswith("/modi/4c4598c164234e7dae12629866f53d02e25a5bb4/go.mod"))
        self.assertEqual(digest, "7d11f6e2b92cf322db08f5cd00a28357006edfd43ceb6aa835a63c05a9678ebd")
        for url, _ in paths.values():
            self.assertTrue(url.startswith("https://raw.githubusercontent.com/mkusaka/"))

    @patch.dict("os.environ", {"HTTPS_PROXY": "https://synthetic@example.invalid"}, clear=True)
    @patch("stage_public.subprocess.run")
    def test_proxy_identity_rejected_before_fetch(self, run):
        with self.assertRaises(ValueError):
            fetch("https://raw.githubusercontent.com/mkusaka/example")
        run.assert_not_called()

    @patch("stage_public.time.sleep")
    @patch("stage_public.subprocess.run")
    def test_retry_discards_first_body(self, run, sleep):
        from subprocess import CompletedProcess
        run.side_effect = [CompletedProcess([], 0, b"retry503"), CompletedProcess([], 0, b"correct200")]
        self.assertEqual(fetch("https://raw.githubusercontent.com/mkusaka/example"), b"correct")
        sleep.assert_called_once_with(1)
