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

    def test_lock_controls_require_the_specific_hold_and_an_independent_cli_patch(self):
        path, _ = tf.SCOPES[0]
        case = len(tf.LEGACY)
        denied = subprocess.CompletedProcess([], 1, b"", b"renovo: Terraform provider lock verification required\n")
        cli = json.dumps({path: tf.CLI.replace("1.8.1", "1.8.2")}).encode()
        allowed = subprocess.CompletedProcess([], 0, cli, b"")
        with patch.object(subprocess, "run", side_effect=[denied, allowed]):
            tf.controls("synthetic", case)
        for wrong in [allowed, subprocess.CompletedProcess([], 1, b"", b"renovo: incomplete lookup"),
                      subprocess.CompletedProcess([], 1, b"partial", denied.stderr)]:
            with patch.object(subprocess, "run", return_value=wrong), self.assertRaises(ValueError):
                tf.controls("synthetic", case)
        with patch.object(subprocess, "run", return_value=denied), self.assertRaises(ValueError):
            tf.controls("synthetic", case)

    def test_legacy_controls_reject_partial_or_rebound_inventory(self):
        deps = [dict(datasource=row[1], name=row[3], current=row[4]) for row in tf.EXPECTED]
        for items, accepted in [([deps[0], deps[2]], True), ([deps[0]], False), (deps, False),
                                ([deps[0], dict(deps[2], name="hashicorp/cloud")], False)]:
            result = subprocess.CompletedProcess([], 0, json.dumps(items).encode(), b"")
            with patch.object(subprocess, "run", return_value=result):
                if accepted:
                    tf.controls("synthetic", 0)
                else:
                    with self.assertRaises(ValueError):
                        tf.controls("synthetic", 0)

    def test_failure_uses_static_phase_and_case(self):
        argv = ["probe", "untrusted", "--binary", str(Path(__file__))]
        output = io.StringIO()
        with patch.object(sys, "argv", argv), patch.object(tf, "reference", return_value=tf.EXPECTED), \
                patch.object(tf, "compare", side_effect=[None, ValueError("private input")]), \
                contextlib.redirect_stdout(output), self.assertRaises(SystemExit) as failure:
            tf.main()
        self.assertEqual(failure.exception.code, 1)
        self.assertEqual(output.getvalue(), "terraform_types_oracle.py: phase 4 case 2\n")
