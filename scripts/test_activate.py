import fcntl
import hashlib
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from activate import current, switch


class Activation(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.first = switch(self.root, "empty", b"first")["current"]

    def test_reversible(self):
        second = switch(self.root, self.first, b"second")
        self.assertEqual(second["previous"], self.first)
        with self.assertRaises(ValueError):
            switch(self.root, self.first, b"third")
        self.assertEqual((self.root / "current").read_bytes(), b"second")
        self.assertEqual(switch(self.root, second["current"], b"first")["current"], self.first)
        self.assertEqual(switch(self.root, self.first, b"first")["previous"], self.first)

    def test_cannot_replace_unknown_or_linked_files(self):
        key = hashlib.sha256(b"second").hexdigest()
        (self.root / key).symlink_to(self.first)
        with self.assertRaises(ValueError):
            switch(self.root, self.first, b"second")
        self.assertEqual(current(self.root), self.first)
        (self.root / self.first).chmod(0o700)
        with self.assertRaises(ValueError):
            switch(self.root, self.first, b"third")

    def test_exclusive_and_private(self):
        fd = os.open(self.root, os.O_DIRECTORY)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX)
            with self.assertRaises(BlockingIOError):
                switch(self.root, self.first, b"second")
        finally:
            os.close(fd)
        self.root.chmod(0o750)
        with self.assertRaises(ValueError):
            switch(self.root, self.first, b"second")

    def test_interrupted_change(self):
        with patch("activate.os.replace", side_effect=OSError):
            with self.assertRaises(OSError):
                switch(self.root, self.first, b"second")
        self.assertEqual(current(self.root), self.first)
        self.assertFalse(list(self.root.glob("pending-*")))
        self.assertEqual(switch(self.root, self.first, b"second")["previous"], self.first)

    def test_both_attestations_before_activation_and_replay(self):
        import subprocess
        from activate import activate
        from test_verify_candidates import Pair

        pair = Pair("test_pair_checks_each_claim_and_machine")
        pair.setUp()
        self.addCleanup(pair.doCleanups)
        archive = pair.root / "renovo-linux-x86_64" / "renovo.tar.gz"
        approved = hashlib.sha256(archive.read_bytes()).hexdigest()

        def git(argv, **kwargs):
            data = pair.revision.encode() if argv[1] == "rev-parse" else b""
            return subprocess.CompletedProcess(argv, 0, stdout=data)

        with patch("activate.platform.machine", return_value="x86_64"), \
             patch("activate.subprocess.run", side_effect=git), \
             patch("verify_candidates.authenticate") as authenticate:
            args = (pair.root, pair.revision, self.root, self.first, approved)
            authenticate.side_effect = [None, ValueError()]
            with self.assertRaises(ValueError):
                activate(*args)
            self.assertEqual(current(self.root), self.first)
            authenticate.side_effect = None
            with self.assertRaises(ValueError):
                activate(*args[:-1], "0"*64)
            self.assertEqual(current(self.root), self.first)
            changed = activate(*args)
            self.assertNotEqual(changed["current"], self.first)
            self.assertEqual(current(self.root), changed["current"])
            with self.assertRaises(ValueError):
                activate(*args)
