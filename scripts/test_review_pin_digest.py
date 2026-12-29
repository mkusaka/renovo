"""Synthetic operator commitment vectors. No worker or publication endpoints."""
from contextlib import redirect_stderr, redirect_stdout
import io
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import review_pin_digest as review


class Review(unittest.TestCase):
    def setUp(self):
        root = tempfile.TemporaryDirectory()
        self.addCleanup(root.cleanup)
        self.files = []
        for i, value in enumerate([
            '// π\r\n{}', '{"devDependencies":{"a":"^1.0.0"}}\n', 'lock-before\r\n',
            '{"devDependencies":{"a":"1.0.1"}}\n', 'lock-after\r\n',
        ]):
            path = Path(root.name) / f"private-review-{i}"
            path.write_bytes(value.encode())
            self.files.append(path)

    def digest(self, manager="yarn", mode="selected", base="a" * 40):
        return review.commitment(manager, mode, base, *self.files)

    def test_frame_is_byte_exact(self):
        expected = "9d767d320fb16d80cfdf4d7dc92609e0b77c621f95d5659546efe880925715f2"
        self.assertEqual(self.digest(), expected)
        self.assertEqual(12, len({self.digest(manager, mode, base)
                                  for manager in review.LOCKS
                                  for mode in ("all", "selected")
                                  for base in ("a" * 40, "a" * 64)}))
        for path in self.files:
            original = path.read_bytes()
            path.write_bytes(original + b" ")
            self.assertNotEqual(expected, self.digest())
            path.write_bytes(original)

    def test_no_implicit_files_or_refs(self):
        for base in ("HEAD", "0" * 40, "A" * 40, "a" * 41, "a" * 40 + "\n"):
            with self.assertRaises(ValueError):
                self.digest(base=base)
        with self.assertRaises(ValueError):
            self.digest(mode="full")
        with self.assertRaises(ValueError):
            self.digest(manager="bun")
        self.files[0].unlink()
        self.files[0].symlink_to(self.files[1])
        with self.assertRaises(OSError):
            self.digest()

    def test_failures_are_redacted(self):
        names = ("config", "original-manifest", "original-lock", "approved-manifest", "approved-lock")
        argv = ["digest", "--manager", "yarn", "--mode", "selected", "--base", "a" * 40]
        for name, path in zip(names, self.files, strict=True):
            argv += ["--" + name, str(path)]
        for data in (b"", b"\xff"):
            self.files[-1].write_bytes(data)
            err, out = io.StringIO(), io.StringIO()
            with patch("sys.argv", argv), redirect_stderr(err), redirect_stdout(out):
                self.assertEqual(review.main(), 1)
            self.assertNotIn("private", err.getvalue())
            self.assertEqual(out.getvalue(), "")
        with patch.object(review, "LIMIT", 16), self.assertRaises(ValueError):
            self.digest()
