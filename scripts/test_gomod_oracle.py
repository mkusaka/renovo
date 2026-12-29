import json
import subprocess
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import gomod_oracle as oracle


class GoOracle(unittest.TestCase):
    def setUp(self):
        self.files = oracle.fixtures()
        self.rows = []
        for file, text in self.files.items():
            for line in text.splitlines():
                parts = line.split()
                if not parts:
                    continue
                if parts[0] in ("go", "toolchain"):
                    self.rows.append(dict(file=file, datasource="golang-version", name="go",
                                          current=parts[1].removeprefix("go"), pseudo=False,
                                          type="golang" if parts[0] == "go" else "toolchain"))
                elif "example.invalid/lib" in line:
                    name, pin = line.strip().removeprefix("require ").split()[:2]
                    self.rows.append(dict(file=file, datasource="go", name=name, current=pin,
                                          type="indirect" if line.endswith("// indirect") else "require",
                                          pseudo="-" in pin))
        self.actual = [
            {key: row[key] for key in ("file", "name", "current", "datasource")} | {"manager": "gomod"}
            for row in self.rows if row["type"] != "golang"
        ]

    def test_exact_rows_and_only_aggregate_output(self):
        result = SimpleNamespace(stdout=json.dumps(self.actual[::-1]).encode())
        with patch.object(oracle, "reference", return_value=self.rows), \
                patch.object(subprocess, "run", return_value=result) as runner:
            summary = oracle.replay("checkout", "renovo")
        self.assertEqual(summary, dict(files=3, modules=42, pseudo_versions=7,
                                       toolchains=3, excluded_floors=3))
        self.assertEqual(runner.call_args.args[0], ["renovo", "extract"])
        self.assertEqual(runner.call_args.kwargs["env"], {})
        self.assertEqual(json.loads(runner.call_args.kwargs["input"])["files"], self.files)

    def test_duplicate_missing_and_substituted_pins_rejected(self):
        for case in (self.actual[1:], self.actual + self.actual[:1]):
            with self.assertRaises(ValueError):
                oracle.compare(self.files, self.rows, case)
        for key, value in (("manager", "ocb"), ("file", "other/go.mod"),
                           ("name", "other"), ("current", "v9.0.0"), ("datasource", "go")):
            changed = [self.actual[0] | {key: value}] + self.actual[1:]
            with self.assertRaises(ValueError):
                oracle.compare(self.files, self.rows, changed)

    def test_reference_drift_is_visible(self):
        for row in self.rows:
            if row["pseudo"]:
                with self.assertRaises(ValueError):
                    oracle.compare(self.files, [r | {"pseudo": False} if r is row else r
                                                for r in self.rows], self.actual)
        with self.assertRaises(ValueError):
            oracle.compare(self.files, self.rows[1:], self.actual)

    def test_redacted_failures(self):
        error = subprocess.CalledProcessError(1, "sensitive", stderr=b"private-output")
        with patch.object(oracle.sys, "argv", ["gomod_oracle.py", "private"]), \
                patch.object(oracle, "verify", side_effect=error), \
                self.assertRaises(SystemExit) as caught:
            oracle.main()
        self.assertEqual(str(caught.exception), "Go reference verification failed")
