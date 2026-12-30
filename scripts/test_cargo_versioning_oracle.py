import json
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import cargo_versioning_oracle as oracle


def controls():
    # Hosted replay supplies immutable files. Unit tests need no external checkout.
    with patch.object(oracle, "read_files", side_effect=lambda path, _: {"fixture": path.name}), \
            patch.object(oracle, "audit", side_effect=lambda files: (oracle.EXPECTED[files["fixture"]], {})):
        return list(oracle.cases(Path("corpus")))


class CargoVersioning(unittest.TestCase):
    def test_locked_and_bumped_cargo_controls(self):
        locked, bumped, empty = controls()
        self.assertEqual(locked[0], bumped[0])
        self.assertEqual({name: row["newVersion"] for name, row in locked[1]},
                         {"rustix": "1.1.7", "signal-hook": "0.4.7"})
        self.assertEqual({name: row["newVersion"] for name, row in bumped[1]}, oracle.TARGETS)
        self.assertTrue(all(row["rangeStrategy"] == "bump" for _, row in bumped[1]))
        self.assertEqual(empty[1], [])

    @patch("cargo_versioning_oracle.subprocess.run")
    @patch("cargo_versioning_oracle.verify")
    def test_reference_uses_reviewed_upstream_get_new_value(self, verify, process):
        rows = controls()[1][1]
        inputs = [row for _, row in rows]
        root = Path("/reviewed")
        values = [row["newVersion"] for row in inputs]
        process.return_value = SimpleNamespace(stdout=json.dumps({"values": values}).encode(), stderr=b"")
        self.assertEqual(oracle.capture(root, inputs), values)
        verify.assert_called_once_with(root)
        self.assertIn("api.getNewValue(input)", process.call_args.args[0][-1])
        self.assertEqual(json.loads(process.call_args.kwargs["input"]), inputs)
        self.assertEqual(process.call_args.kwargs["cwd"], root)
        process.return_value.stdout = b'{"values":["incomplete"]}'
        with self.assertRaises(ValueError):
            oracle.capture(root, inputs)

    @patch("cargo_versioning_oracle.subprocess.run")
    def test_candidate_must_report_exact_upstream_values(self, process):
        files, rows = controls()[1]
        values = [row["newVersion"] for _, row in rows]
        updates = [
            dict(dep=dict(manager="cargo", datasource="crate", name=name,
                          current=row["currentValue"], file="Cargo.toml"), next=value)
            for (name, row), value in zip(rows, values, strict=True)
        ]
        job = dict(manager="cargo", workspace=".", updates=updates)
        report = dict(schema=1, dependencies=2, warnings=[], groups=[dict(name="group", checked_files=["Cargo.toml"], jobs=[job])])
        process.return_value = SimpleNamespace(stdout=json.dumps(report).encode(), stderr=b"")
        self.assertEqual(oracle.compare("candidate", files, rows, values), 2)
        request = json.loads(process.call_args.kwargs["input"])
        self.assertEqual(request["releases"], {f"crate:{name}": [version]
                                               for name, version in oracle.TARGETS.items()})
        with self.assertRaises(ValueError):
            oracle.compare("candidate", files, rows, ["9.0.0", values[1]])
