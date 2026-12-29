import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from activate import current, switch
from rollout_shadow import inspect


class RolloutShadow(unittest.TestCase):
    def setUp(self):
        work = TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.data = self.root / "plans"
        self.data.mkdir()
        self.snapshot = self.data / "case.snapshot.json"
        self.ref = self.data / "case.reference.json"
        self.snapshot.write_bytes(b"{}")
        self.ref.write_bytes(b'{"supplied":true}')
        self.approved = inspect(self.data, 2000, 2)["sha256"]
        self.spec = (self.data, 2000, 2, self.approved)
        self.before = switch(self.root, "empty", b"first")["current"]

    def test_reject_partial_or_linked_corpus(self):
        self.ref.unlink()
        with self.assertRaises(ValueError):
            inspect(self.data, 2000, 2)
        self.ref.symlink_to(self.snapshot)
        with self.assertRaises(ValueError):
            inspect(self.data, 2000, 2)

    @patch("activate.service_uid", return_value=1001)
    @patch("rollout_shadow.audit")
    def test_files_limits_and_failures_are_bound_to_activation(self, audit, _uid):
        for spec in [(self.data, 2001, 2, self.approved), (self.data, 2000, 3, self.approved)]:
            with self.assertRaises(ValueError):
                switch(self.root, self.before, b"candidate", shadow=spec)
        for path in (self.snapshot, self.ref):
            original = path.read_bytes()
            path.write_bytes(original + b" ")
            with self.assertRaises(ValueError):
                switch(self.root, self.before, b"candidate", shadow=self.spec)
            path.write_bytes(original)
        audit.assert_not_called()
        good = dict(warnings=0, differences=0, over_budget=False)
        for key in good:
            audit.return_value = {**good, key: 1}
            with self.assertRaises(ValueError):
                switch(self.root, self.before, b"candidate", shadow=self.spec)
            self.assertEqual(current(self.root), self.before)
        audit.return_value = good
        result = switch(self.root, self.before, b"candidate", shadow=self.spec)
        self.assertNotEqual(self.before, result["current"])
        self.assertTrue(os.path.samefile(self.root / "current", audit.call_args.args[2]))
