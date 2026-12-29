"""Upstream declarations determine expected edits, independent of the candidate."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest

from public_shadow_export import pair, export
from compare import REVISION, load


class Export(unittest.TestCase):
    def setUp(self):
        self.files = {
            "package.json": json.dumps({"dependencies": {"leaf": "^1.0.0"}, "devDependencies": {}}),
            "package-lock.json": json.dumps({"packages": {"node_modules/leaf": {"version": "1.1.0"}}}),
        }
        self.ref = dict(inputs=[["dependencies", "leaf", "^1.0.0", "1.1.0"]],
                        bump_both=dict(changes=[["leaf", "^1.1.0"]]), auto_locked=dict(changes=[]))

    def test_group_and_catalog(self):
        snapshot, expected = pair(self.files, self.ref, "bump", False)
        self.assertEqual(load(snapshot)["releases"], {"npm:leaf": ["1.0.0", "1.1.0"]})
        report = load(expected)
        self.assertEqual(report["revision"], REVISION)
        self.assertEqual(report["snapshot_sha256"], hashlib.sha256(snapshot).hexdigest())
        group, = report["groups"]
        self.assertEqual(group["name"], "combined")
        row, = group["updates"]
        self.assertEqual(row["dep"]["current"], "^1.0.0")
        self.assertEqual(row["next"], "^1.1.0")
        snapshot, expected = pair(self.files, self.ref, "auto", True)
        self.assertEqual(load(snapshot)["releases"], {"npm:leaf": ["1.1.0"]})
        self.assertEqual(load(expected)["groups"], [])

    def test_duplicate_noop_and_stale_inputs(self):
        for changes in ([["leaf", "^1.1.0"]] * 2, [["leaf", "^1.0.0"]]):
            with self.assertRaises(ValueError):
                pair(self.files, dict(self.ref, bump_both=dict(changes=changes)), "bump", False)
        with self.assertRaises(ValueError):
            pair(self.files, dict(self.ref, inputs=[]), "bump", False)

    def test_no_overwrite(self):
        with tempfile.TemporaryDirectory() as work:
            with self.assertRaises(ValueError):
                export(None, None, Path(work))
