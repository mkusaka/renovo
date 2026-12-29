import json
from pathlib import Path
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import helm_oracle as oracle


class HelmOracle(unittest.TestCase):
    def setUp(self):
        self.docs = {key: "synthetic " + key for key in oracle.INDEXES}
        self.reference = {
            key: {chart: [f"1.{j}.{v}" for v in reversed(range(n))]
                  for j, (chart, n) in enumerate(counts.items()) if n}
            for key, (_, counts) in oracle.INDEXES.items()
        }

    def cli(self, cmd, *, input, env, check, timeout, capture_output):
        self.assertEqual(cmd[:3], ["renovo", "releases-for", "helm"])
        self.assertEqual(env, {})
        self.assertTrue(check and timeout and capture_output)
        key, = [k for k, v in self.docs.items() if v.encode() == input]
        self.assertIn(cmd[3], oracle.INDEXES[key][1])
        versions = self.reference[key].get(cmd[3], [])
        return SimpleNamespace(stdout=json.dumps(sorted(versions)).encode())

    def test_exact_order_independent_reference_and_empty_chart(self):
        with patch.object(subprocess, "run", side_effect=self.cli) as run:
            summary = oracle.compare("renovo", self.docs, self.reference)
            self.assertEqual(run.call_count, 7)
            self.assertEqual((summary["indexes"], summary["cases"], summary["versions"]), (3, 7, 91))
            self.assertEqual(len(summary["projection_sha256"]), 64)
            self.assertNotIn("synthetic", json.dumps(summary))

    def test_no_version_substitution_or_identity_drift(self):
        with patch.object(subprocess, "run", side_effect=self.cli):
            for case in ["wrong-version", "duplicate", "missing", "extra"]:
                with self.subTest(case=case):
                    changed = json.loads(json.dumps(self.reference))
                    rows = changed["index.yaml"]
                    if case == "wrong-version":
                        rows["airflow"][0] = "9.9.9"
                    elif case == "duplicate":
                        rows["airflow"][0] = rows["airflow"][1]
                    elif case == "missing":
                        del rows["airflow"]
                    else:
                        rows["other"] = ["1.0.0"]
                    with self.assertRaises(ValueError):
                        oracle.compare("renovo", self.docs, changed)

    def test_fixture_hash_precedes_execution(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(oracle, "verify") as verify:
            charts = Path(tmp) / "lib/modules/datasource/helm/__fixtures__"
            charts.mkdir(parents=True)
            (charts / "index.yaml").write_bytes(b"changed")
            with self.assertRaises(ValueError):
                oracle.inputs(Path(tmp))
            verify.assert_called_once_with(Path(tmp))

    def test_failed_reference_has_no_path_or_process_output(self):
        failure = subprocess.CalledProcessError(2, "private", stderr=b"sensitive")
        with patch.object(oracle.sys, "argv", ["helm_oracle.py", "private-root"]), \
                patch.object(oracle, "inputs", side_effect=failure), \
                self.assertRaises(SystemExit) as err:
            oracle.main()
        self.assertEqual(str(err.exception), "Helm reference verification failed")
