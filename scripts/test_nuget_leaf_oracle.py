"""Bound the independent NuGet restore comparison to its synthetic local inputs."""
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import io
import zipfile

import nuget_leaf_oracle as oracle


class NugetLeafOracle(unittest.TestCase):
    def test_archive_and_identity_are_deterministic(self):
        one = oracle.archive(oracle.PACKAGE, oracle.NEW)
        self.assertEqual(one, oracle.archive(oracle.PACKAGE, oracle.NEW))
        self.assertNotEqual(oracle.content_hash(one),
                            oracle.content_hash(oracle.archive(oracle.PACKAGE, oracle.OLD)))
        with zipfile.ZipFile(io.BytesIO(one)) as package:
            self.assertEqual(package.namelist(), [oracle.PACKAGE + ".nuspec", "lib/net10.0/_._"])
            self.assertIn(b"<version>1.1.0</version>", package.read(oracle.PACKAGE + ".nuspec"))
            self.assertEqual(package.read("lib/net10.0/_._"), b"")

    def test_sdk_selection_is_exact_and_feed_is_private(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            def run(command, *, cwd, env, **kwargs):
                self.assertEqual(cwd, root)
                self.assertEqual(json.loads((root / "global.json").read_text()), {
                    "sdk": {"version": oracle.SDK, "rollForward": "disable", "allowPrerelease": False},
                })
                self.assertEqual(env["HOME"], str(root / "home"))
                self.assertNotIn("NUGET_AUTH_TOKEN", env)
                return subprocess.CompletedProcess(command, 0, (oracle.SDK + "\n").encode(), b"")
            with patch.object(oracle.subprocess, "run", side_effect=run):
                _, config, packages = oracle.prepare(root, root / "dotnet")
            self.assertIn("<clear/>", config.read_text())
            self.assertEqual(len(packages), 3)

    def test_exact_direct_rows_required(self):
        blobs = {(package, version): oracle.archive(package, version)
                 for package, version in ((oracle.OTHER, oracle.KEEP), (oracle.PACKAGE, oracle.OLD))}
        records = {package: dict(type="Direct", requested=f"[{version}, )", resolved=version,
                                  contentHash=oracle.content_hash(blobs[package, version]))
                   for package, version in blobs}
        report = dict(version=1, dependencies={"net10.0": records})
        path = "packages.lock.json"
        oracle.verify_rows({path: json.dumps(report)}, path, oracle.OLD, blobs)
        records[oracle.PACKAGE]["contentHash"] = "wrong"
        with self.assertRaises(ValueError):
            oracle.verify_rows({path: json.dumps(report)}, path, oracle.OLD, blobs)

    def test_central_and_shadow_inputs_retain_all_props(self):
        cases = list(oracle.scenarios())
        self.assertEqual([(file, lock) for file, lock, _, _ in cases], [
            (oracle.PROJECT, "packages.lock.json"),
            (oracle.PROJECT, "locks/App.lock.json"),
            (oracle.NESTED, "locks/App.packages.lock.json"),
            (oracle.NESTED, "src/app/packages.lock.json"),
        ])
        for file, _, before, after in cases:
            self.assertEqual(set(before), set(after))
            self.assertEqual([path for path in before if before[path] != after[path]], [file])
        self.assertNotIn("RestorePackagesWithLockFile", cases[2][2][oracle.NESTED])
        self.assertEqual(cases[3][2]["src/app/Directory.Build.props"], "<Project/>")

    def test_locked_restore_cannot_rewrite_the_candidate(self):
        path = "locks/App.lock.json"
        files = {oracle.PROJECT: oracle.project(oracle.OLD, path), path: "lock"}

        def run(command, *, cwd, env, **kwargs):
            self.assertIn("--locked-mode", command)
            self.assertIn("--no-http-cache", command)
            self.assertEqual(command[command.index("--configfile") + 1], "local-config")
            self.assertEqual(env, {"HOME": "isolated"})
            (cwd / path).write_text("rewritten")
            return subprocess.CompletedProcess(command, 0, b"", b"")

        with tempfile.TemporaryDirectory() as root, patch.object(oracle.subprocess, "run", side_effect=run):
            with self.assertRaises(ValueError):
                oracle.restore(Path(root), "dotnet", {"HOME": "isolated"}, "local-config",
                               "frozen", files, path, locked=True)
