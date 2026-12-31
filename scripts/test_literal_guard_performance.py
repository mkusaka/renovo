"""Static correctness tests for the isolated literal guard benchmark inputs."""
import unittest

from compare import load
from literal_guard_performance import audit, fixtures, DENIAL


class LiteralGuardPerformance(unittest.TestCase):
    def test_exact_roster_and_determinism(self):
        cases, controls = fixtures(16, 32, 4)
        self.assertEqual((cases, controls), fixtures(16, 32, 4))
        self.assertEqual([case[0] for case in cases], [
            "cargo-dense", "cargo-dense-noise", "cargo-compatible-noise", "nuget-dense-noise", "nuget-spread-noise"
        ])
        for label, data, kind, names in cases:
            obj = load(data)
            source = "crate" if kind.startswith("cargo") else "nuget"
            self.assertEqual(set(obj["releases"]), {f"{source}:{name}" for name in names})
            self.assertEqual(len(names), 16)
            self.assertEqual(sum(p.endswith(".txt") for p in obj["files"]), 0 if label == "cargo-dense" else 32)
            if kind == "cargo-compatible":
                self.assertTrue(all(values == ["1.3.0"] for values in obj["releases"].values()))
            if kind == "nuget":
                self.assertIn("RestorePackagesWithLockFile", obj["files"]["unrelated/Unused.csproj"])
                paths = [p for p in obj["files"] if p.endswith("App.csproj")]
                self.assertEqual(len(paths), 4 if "spread" in label else 1)
                self.assertEqual(sum(obj["files"][p].count("<PackageReference ") for p in paths), 16)
        self.assertEqual(len(controls), 6)
        self.assertTrue(all(reason == DENIAL for _, _, reason in controls))
        rejected = {label: load(data)["files"] for label, data, _ in controls}
        self.assertIn("extra/Cargo.toml", rejected["cargo-nested"])
        self.assertIn("Cargo.lock", rejected["cargo-lock"])
        self.assertIn("[workspace]", rejected["cargo-workspace"]["Cargo.toml"])
        self.assertIn("projects/0001/packages.lock.json", rejected["nuget-lock"])
        self.assertIn("projects/0001/packages.App.lock.json", rejected["nuget-named-lock"])
        self.assertIn("RestoreLockedMode", rejected["nuget-props"]["Directory.Build.props"])

    def test_audit_detects_missing_changed_or_double_update(self):
        deps = ["fixture-0000", "fixture-0001"]
        updates = [dict(dep=dict(manager="cargo", datasource="crate", file="Cargo.toml", name=name,
                                 current="1.2.3"), next="2.0.0") for name in deps]
        report = dict(schema=1, complete=True, warnings=[], dependencies=2,
                      groups=[dict(name="all (major)", checked_files=["Cargo.toml"],
                                   jobs=[dict(manager="cargo", workspace=".", updates=updates)])])
        audit(report, "cargo", deps)
        saved = updates.pop()
        with self.assertRaises(ValueError):
            audit(report, "cargo", deps)
        updates.append(saved)
        saved["next"] = "1.3.0"
        with self.assertRaises(ValueError):
            audit(report, "cargo", deps)
        saved["next"] = "2.0.0"
        updates.append(updates[0])
        with self.assertRaises(ValueError):
            audit(report, "cargo", deps)
        report["groups"] = []
        audit(report, "nuget", deps)
        audit(report, "cargo-compatible", deps)
        report["warnings"] = ["bad"]
        with self.assertRaises(ValueError):
            audit(report, "nuget", deps)

    def test_shape_limits(self):
        for args in ((7, 0, 2), (2049, 0, 3), (16, 4097, 2), (16, 0, 3), (16, 0, 1)):
            with self.assertRaises(ValueError):
                fixtures(*args)


if __name__ == "__main__":
    unittest.main()
