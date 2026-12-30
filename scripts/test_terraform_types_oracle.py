"""The Terraform comparison must keep strict JSON and log only trusted numbers."""
import contextlib
import io
import json
from pathlib import Path
import shutil
import subprocess
import sys
import unittest
from unittest.mock import patch

import terraform_types_oracle as tf


def results():
    return [tf.EXPECTED] * 3 + [[*tf.EXPECTED, tf.CLI_ROW]]


class TerraformTypes(unittest.TestCase):
    @unittest.skipUnless(shutil.which("node"), "requires Node")
    def test_probe_and_object_decoder_agree(self):
        # Run the actual serialization statement over synthetic comparison rows.
        program = "const results=" + json.dumps(results()) + ";\n" + tf.PROBE.strip().splitlines()[-1]
        output = subprocess.check_output(["node", "-e", program], timeout=30, stderr=subprocess.PIPE)
        self.assertEqual(tf.decode(output), tf.EXPECTED)

    def test_rejects_changed_roles_missing_cli_and_duplicate_fields(self):
        rows = results()
        changed = [*rows]
        changed[2] = [row[:-1] + ["wrong"] for row in tf.EXPECTED]
        for malformed in [json.dumps(rows), '{"results":[],"results":' + json.dumps(rows) + '}',
                          json.dumps({"results": changed}), json.dumps({"results": [tf.EXPECTED] * 4}),
                          json.dumps({"results": rows, "extra": True})]:
            with self.assertRaises(ValueError):
                tf.decode(malformed)

    def test_failure_uses_static_phase_and_case(self):
        argv = ["probe", "untrusted", "--binary", str(Path(__file__))]
        output = io.StringIO()
        with patch.object(sys, "argv", argv), patch.object(tf, "reference", return_value=tf.EXPECTED), \
                patch.object(tf, "compare", side_effect=[None, ValueError("private input")]), \
                contextlib.redirect_stdout(output), self.assertRaises(SystemExit) as failure:
            tf.main()
        self.assertEqual(failure.exception.code, 1)
        self.assertEqual(output.getvalue(), "terraform_types_oracle.py: phase 4 case 2\n")
