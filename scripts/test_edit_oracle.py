"""Exercise exact-text comparisons without executing a package manager."""
import json
import tomllib
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

from compare import load
from edit_oracle import REFERENCE, SNAPSHOT, capture, edit_differences, validate


class Edits(unittest.TestCase):
    def test_upstream_capture_preserves_context_and_prefixes(self):
        data = SNAPSHOT.read_bytes()
        report = load(REFERENCE.read_bytes())
        validate(data, report)
        npm = json.loads(report["edits"]["package.json"])
        self.assertEqual(npm["version"], "1.0.0")
        self.assertEqual(npm["dependencies"]["widget"], "1.1.0")
        self.assertEqual(npm["devDependencies"]["@scope/tool"], "^1.1.0")
        cargo = tomllib.loads(report["edits"]["Cargo.toml"])
        self.assertEqual(cargo["package"]["version"], "1.0.0")
        self.assertEqual(cargo["dependencies"]["widget"], "=1.1.0")
        self.assertEqual(cargo["dependencies"]["tool"], {"version": "1.1.0", "features": ["derive"]})
        self.assertIn("# 1.0.0 stays in this comment", report["edits"]["Cargo.toml"])

    def test_context_only_edits_missing_and_extra_files_fail(self):
        expected = load(REFERENCE.read_bytes())["edits"]
        self.assertEqual(edit_differences(expected, dict(reversed(expected.items()))), 0)
        for actual in [
            {**expected, "package.json": expected["package.json"].rstrip()},
            {**expected, "Cargo.toml": expected["Cargo.toml"].replace("\n", "\r\n")},
            {**expected, "unexpected": None},
            {"package.json": expected["package.json"]},
        ]:
            self.assertEqual(edit_differences(expected, actual), 1)

    def test_refuse_stale_snapshot_and_unverified_checkout(self):
        with self.assertRaises(ValueError):
            validate(SNAPSHOT.read_bytes() + b" ", load(REFERENCE.read_bytes()))
        with TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "renovate.tgz").write_bytes(b"unexpected")
            with self.assertRaises(ValueError):
                capture(root, SNAPSHOT.read_bytes())
