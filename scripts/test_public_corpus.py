import hashlib
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from subprocess import CompletedProcess

from public_corpus import probes, read_files, replay


class PublicCorpus(unittest.TestCase):
    def test_pinned_bytes(self):
        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            file = root / "go.mod"
            file.write_bytes(b"module demo\r\n")
            case = {"go.mod": hashlib.sha256(file.read_bytes()).hexdigest()}
            self.assertEqual(read_files(root, case), {"go.mod": "module demo\r\n"})
            file.write_bytes(b"module demo\n")
            with self.assertRaises(ValueError):
                read_files(root, case)

    def test_missing_probe_does_not_remove_pseudo_version(self):
        pin = "v0.0.0-20240101000000-0123456789ab"
        deps = [dict(manager=m, datasource=d, name="demo", current=v)
                for m, d, v in [("gomod", "go", pin), ("npm", "npm", "^1.2.3"),
                                ("github-actions", "github-tags", "v4"),
                                ("bundler", "rubygems", "~> 3.4")]]
        self.assertEqual(probes(deps), {"go:demo": [pin], "npm:demo": ["1.2.3", "1.2.4"],
                                        "github-tags:demo": ["v4", "v5"],
                                        "rubygems:demo": ["3.4", "4.0.0"]})

    def test_unrelated_failure_is_not_an_unsupported_config(self):
        with patch("public_corpus.subprocess.run", side_effect=[
                CompletedProcess([], 0, b"[]"), CompletedProcess([], 1, b"", b"unexpected")]):
            with self.assertRaises(ValueError):
                replay("unused", {"renovate.json5": "{}"})
