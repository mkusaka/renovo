import contextlib
import io
import subprocess
import unittest
from unittest.mock import patch

import npm_timestamp_matrix as matrix


class TimestampMatrix(unittest.TestCase):
    def test_invalid_arguments_do_not_echo_paths(self):
        with patch("sys.argv", [
            "npm_timestamp_matrix.py", "/private/reference", "--binary", "/private/renovo", "/private/extra"
        ]), contextlib.redirect_stderr(io.StringIO()) as stderr:
            with self.assertRaises(SystemExit) as status:
                matrix.main()
        self.assertEqual(status.exception.code, 2)
        self.assertEqual(stderr.getvalue(), "invalid npm timestamp comparison arguments\n")

    def test_same_manifest_and_policy_matrix_exercises_both_modes(self):
        rows, expected = matrix.matrix()
        self.assertEqual(len(rows), 20)
        self.assertEqual(len(expected), 20)
        for index in (0, 10):
            self.assertEqual(expected[index], [])
            self.assertEqual(expected[index + 5], [
                ["helper", "tools/package.json"], ["library", "package.json"],
            ])
            self.assertEqual(expected[index + 1], [["helper", "tools/package.json"]])
            self.assertEqual(expected[index + 2], [["library", "package.json"]])
        for row, decisions in zip(rows, expected, strict=True):
            self.assertEqual(row["policy"]["ignoreDeps"], ["ignored"])
            self.assertIn("ignored", row["published"])
            self.assertNotIn(["ignored", "package.json"], decisions)

    def test_cli_errors_hide_paths_and_subprocess_diagnostics(self):
        for error in (
            OSError("/private/reference"),
            subprocess.CalledProcessError(1, ["/private/renovo"], b"private stdout", b"private stderr"),
            ValueError("/private/policy"),
        ):
            with self.subTest(error=type(error).__name__), patch.object(
                matrix.Path, "resolve", return_value=matrix.Path("/private/renovo")
            ), patch.object(matrix, "run", side_effect=error), patch(
                "sys.argv", ["npm_timestamp_matrix.py", "/private/reference", "--binary", "/private/renovo"]
            ), contextlib.redirect_stdout(io.StringIO()) as stdout, contextlib.redirect_stderr(
                io.StringIO()
            ) as stderr:
                with self.assertRaises(SystemExit) as status:
                    matrix.main()
                self.assertEqual(status.exception.code, 1)
                self.assertEqual(stdout.getvalue(), "")
                self.assertEqual(stderr.getvalue(), "npm timestamp comparison failed\n")
