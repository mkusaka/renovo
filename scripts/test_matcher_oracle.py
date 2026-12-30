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
