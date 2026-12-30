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
