"""Exercise the pnpm replay driver without requiring a package manager."""
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import pnpm_oracle as oracle


class Membership(unittest.TestCase):
    def check_cases(self, omit_catalog):
        catalogs = []

        def members(directory, *args):
            self.assertEqual(args, ("-r", "list", "--depth=-1", "--json"))
            source = (directory / "pnpm-workspace.yaml").read_text()
            paths = ["apps/a"]
            if "!apps/docs" not in source:
                paths.append("apps/docs")
            if "apps/**" in source:
                paths.extend(["apps", "apps/a/sub"])
            if source.startswith('packages:\n- "."\n'):
                paths.clear()
            if (directory / "package.json").is_file():
                paths.append(".")
            return json.dumps([{"path": str(directory / folder)} for folder in paths])

        def plan(argv, **options):
            self.assertEqual(argv, ["offline-cli", "plan"])
            self.assertEqual(options["env"], {})
            request = json.loads(options["input"])
            marker = "pnpm-workspace.yaml"
            root = "package.json" if "package.json" in request["files"] else marker
            paths = json.loads(members(options["cwd"], "-r", "list", "--depth=-1", "--json"))
            affected = [str(Path(p["path"]).relative_to(options["cwd"]) / "package.json") for p in paths]
            selected = sorted(set(affected) - {"package.json"})
            if "catalog:" in request["files"][marker]:
                self.assertEqual(request["releases"]["npm:@scope/name"], [oracle.NEW])
                self.assertEqual(request["releases"]["npm:react"], ["18.0.0"])
                catalogs.append(root)
                if not omit_catalog:
                    affected.append(marker)
            shared = dict(affected_groups={"tools": sorted(affected)},
                          blockers=["shared_resolution_disabled", "missing_base_lock"])
            owner = dict(manager="pnpm", lockfile="pnpm-lock.yaml", members=selected,
                         manifest=root, shared_lock=shared)
            report = dict(warnings=[], workspaces=[owner])
            return subprocess.CompletedProcess(argv, 0, json.dumps(report).encode(), b"")

        with tempfile.TemporaryDirectory() as scratch, patch.object(oracle.subprocess, "run", side_effect=plan):
            self.assertEqual(oracle.workspace_members(members, "offline-cli", Path(scratch)), 8)
        self.assertCountEqual(catalogs, ["package.json", "pnpm-workspace.yaml"])

    def test_both_catalog_positions_are_replayed(self):
        self.check_cases(False)

    def test_missing_marker_from_affected_paths_is_a_failure(self):
        with self.assertRaises(ValueError):
            self.check_cases(True)


class Importers(unittest.TestCase):
    def check_cases(self, ignore_stale):
        def generate(directory, *args):
            self.assertEqual(args, ("install", "--offline", "--lockfile-only",
                                    "--ignore-scripts", "--ignore-pnpmfile"))
            prefix = "  .: {}\n" if (directory / "package.json").is_file() else ""
            lock = ("lockfileVersion: '9.0'\n\nimporters:\n\n" + prefix +
                    "  apps/cli:\n    dependencies:\n      lib:\n"
                    "        specifier: workspace:*\n        version: link:../lib\n\n"
                    "  apps/lib: {}\n")
            (directory / "pnpm-lock.yaml").write_text(lock)

        def plan(argv, **options):
            self.assertEqual(argv, ["offline-cli", "plan"])
            self.assertEqual(options["env"], {})
            request = json.loads(options["input"])
            marker, lock = "pnpm-workspace.yaml", "pnpm-lock.yaml"
            self.assertEqual(request["releases"], {"npm:" + oracle.PACKAGE: [oracle.NEW]})
            original = (options["cwd"] / lock).read_text()
            blockers = ["shared_resolution_disabled"]
            if not ignore_stale and request["files"][lock] != original:
                blockers.append("unverified_pnpm_importers")
            shared = dict(affected_groups={"tools": [marker]}, conflicts=[], blockers=blockers)
            owner = dict(manager="pnpm", members=["apps/cli/package.json", "apps/lib/package.json"],
                         manifest="package.json" if "package.json" in request["files"] else marker,
                         lockfile=lock, shared_lock=shared)
            return subprocess.CompletedProcess(argv, 0, json.dumps(dict(workspaces=[owner])).encode(), b"")

        with tempfile.TemporaryDirectory() as scratch, patch.object(oracle.subprocess, "run", side_effect=plan):
            self.assertEqual(oracle.workspace_importers(generate, "offline-cli", Path(scratch)), 10)

    def test_generated_lock_and_four_stale_variants_for_each_root(self):
        self.check_cases(False)

    def test_undetected_stale_importer_is_a_failure(self):
        with self.assertRaises(ValueError):
            self.check_cases(True)
