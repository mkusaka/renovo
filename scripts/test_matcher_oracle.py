"""Check the native extract/plan wire distinction without a reference checkout."""
import json
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import matcher_oracle as oracle


class ManagerCases(unittest.TestCase):
    def test_extract_array_drives_each_manager_through_all_scopes(self):
        names = sorted(oracle.fixture_ids(oracle.ROOT)["Manager"])
        rows = [{"manager": name, "file": f"{name}/manifest", "name": f"{name}-dep"}
                for name in reversed(names)]
        with patch.object(oracle.subprocess, "run", return_value=SimpleNamespace(
                stdout=json.dumps(rows).encode())) as run:
            snapshot, selected, scopes = oracle.manager_cases("renovo")
        self.assertEqual(run.call_args.args[0], ["renovo", "extract"])
        self.assertEqual(json.loads(run.call_args.kwargs["input"]), snapshot)
        self.assertEqual(len(selected), 117)
        self.assertEqual(len(scopes), 4)
        for row in selected:
            options = [config[row["manager"]] for config in scopes]
            self.assertCountEqual(options, [
                {"ignorePaths": []},
                {"ignorePaths": [], "includePaths": ["absent/**"]},
                {"ignorePaths": [], "ignoreDeps": [row["name"]]},
                {"ignorePaths": [row["file"]]},
            ])

    def test_rejects_object_reports_and_duplicate_row_fields(self):
        for raw in (b'{"dependencies":[]}', b'[{"manager":"npm","manager":"bun"}]'):
            with self.subTest(raw=raw), patch.object(
                    oracle.subprocess, "run", return_value=SimpleNamespace(stdout=raw)):
                with self.assertRaises(ValueError):
                    oracle.manager_cases("renovo")

    def test_reference_failure_does_not_echo_inputs(self):
        for category in ("EAGAIN", "TypeError", "unclassified"):
            failure = SimpleNamespace(returncode=1, stderr=f"private {category} data".encode())
            with patch.object(oracle, "verify"), patch.object(
                    oracle.subprocess, "run", return_value=failure):
                with self.assertRaises(SystemExit) as error:
                    oracle.reference(".", [], [])
            self.assertEqual(str(error.exception), f"Matcher reference failed ({category})")
