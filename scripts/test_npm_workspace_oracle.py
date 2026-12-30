"""Offline checks for npm workspace replay and isolation evidence."""
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

import npm_workspace_oracle as oracle


class WorkspaceReplay(unittest.TestCase):
    def test_chain_regeneration_uses_only_the_two_original_frozen_locks(self):
        calls = []

        def install(command, *, cwd, env, **options):
            for flag in ("--offline", "--ignore-scripts", "--package-lock-only", "--no-audit", "--no-fund"):
                self.assertIn(flag, command)
            self.assertEqual(set(env), {"HOME", "PATH", "npm_config_cache", "npm_config_update_notifier"})
            self.assertFalse(Path(env["npm_config_cache"]).exists())
            lock = cwd / "package-lock.json"
            original = json.loads(lock.read_text())["packages"]
            self.assertNotIn("ui", original)
            version = original["api"]["dependencies"]["picocolors"]
            self.assertEqual(json.loads((cwd / "web/package.json").read_text())["dependencies"]["picocolors"], version)
            side = "files" if version == "1.1.0" else "candidates"
            declaration = json.loads((cwd / "package.json").read_text())["workspaces"]
            wrapped = isinstance(declaration, dict)
            local = json.loads((cwd / "package.json").read_text())["dependencies"]["api"]
            self.assertIn(local, ("0.1.0", "^0.1.0"))
            self.assertEqual(json.loads((cwd / "api/package.json").read_text())["devDependencies"]["ui"], local)
            self.assertEqual(json.loads((cwd / "ui/package.json").read_text())["dependencies"]["web"], local)
            caret = local.startswith("^")
            request = oracle.chained_workspace({}, [], "a" * 40, packages_object=wrapped, caret=caret)
            expected = ["web", "api", "ui"]
            self.assertEqual(declaration, {"packages": expected} if wrapped else expected)
            self.assertEqual(json.loads(request[side]["package-lock.json"])["packages"][""]["workspaces"], declaration)
            calls.append((wrapped, caret, side, "--omit=dev" in command))
            lock.write_text(request[side]["package-lock.json"])

        with patch("shutil.which", return_value="npm"), patch("subprocess.run", side_effect=install):
            self.assertEqual(oracle.check_member_chain()["generated_locks"], 12)
        forms = [(False, False), (True, False), (False, True)]
        self.assertEqual(calls, [(wrapped, caret, side, omit) for wrapped, caret in forms
                                 for side in ("files", "candidates") for omit in (False, True)])
        with patch("shutil.which", return_value="npm"), patch("subprocess.run"), self.assertRaises(ValueError):
            oracle.check_member_chain()

    def test_development_links_do_not_reclassify_the_approved_leaf(self):
        request = oracle.linked_workspace({"package": "picocolors"}, [], "a" * 40,
                                          sibling=True, development=True)
        for path, target in [("package.json", "api"), ("api/package.json", "web")]:
            self.assertEqual(json.loads(request["files"][path])["devDependencies"], {target: "0.1.0"})
        for side in ("files", "candidates"):
            packages = json.loads(request[side]["package-lock.json"])["packages"]
            self.assertEqual(packages[""]["devDependencies"], {"api": "0.1.0"})
            self.assertEqual(packages["api"]["devDependencies"], {"web": "0.1.0"})
            self.assertEqual(set(packages["api"]["dependencies"]), {"picocolors"})
            self.assertNotIn("dev", packages["node_modules/picocolors"])

    def test_sibling_preserves_the_root_link_and_stays_outside_the_grants(self):
        receipt = dict(package="picocolors", file="web/package.json")
        original = oracle.linked_workspace(receipt, [], "a" * 64)
        linked = oracle.linked_workspace(receipt, [], "a" * 64, sibling=True)
        for key in ("group", "trusted", "members", "archives"):
            self.assertEqual(linked[key], original[key])
        manifest = json.loads(linked["files"]["api/package.json"])
        self.assertEqual(manifest["dependencies"].pop("web"), "0.1.0")
        self.assertEqual(manifest, json.loads(original["files"]["api/package.json"]))
        for field in ("files", "candidates"):
            lock = json.loads(linked[field]["package-lock.json"])
            self.assertEqual(lock["packages"]["api"]["dependencies"].pop("web"), "0.1.0")
            self.assertEqual(lock, json.loads(original[field]["package-lock.json"]))

    def test_root_link_is_unchanged_and_never_uses_a_registry_approval(self):
        receipt = dict(package="picocolors", file="web/package.json")
        request = oracle.linked_workspace(receipt, [], "a" * 40)
        self.assertEqual([row["file"] for row in request["trusted"]], request["members"])
        self.assertEqual({row["package"] for row in request["trusted"]}, {"picocolors"})
        self.assertEqual(receipt["file"], "web/package.json")
        self.assertEqual(json.loads(request["files"]["package.json"])["dependencies"], {"api": "0.1.0"})
        for field, version in [("files", "1.1.0"), ("candidates", "1.1.1")]:
            packages = json.loads(request[field]["package-lock.json"])["packages"]
            self.assertEqual(packages[""]["dependencies"], {"api": "0.1.0"})
            self.assertEqual(packages["node_modules/api"], dict(link=True, resolved="api"))
            self.assertEqual(packages["api"]["version"], "0.1.0")
            for member in ("web", "api"):
                self.assertEqual(packages[member]["dependencies"], {"picocolors": version})

    def test_replay_uses_only_reviewed_cases(self):
        with patch.object(oracle, "compare_plan") as compare, patch("shutil.which") as which, \
                patch.object(oracle, "compare_chain_plan") as chain, \
                patch.object(oracle, "compare_diagnostics", return_value=10) as diagnostics:
            self.assertEqual(oracle.replay(Path(__file__)),
                             {"replayed": 29, "duplicate_names": 3, "diagnostic_owners": 10})
            diagnostics.assert_called_once()
            chain.assert_called_once()
            self.assertEqual(compare.call_count, len(oracle.CASES) + len(oracle.LOCK_CASES))
            which.assert_not_called()

    def test_chain_plan_needs_only_the_registry_leaf(self):
        fixture = oracle.chained_workspace({}, [], "a" * 40)
        paths = ["api/package.json", "web/package.json"]
        owner = dict(manager="npm", root=".", manifest="package.json",
                     lockfile="package-lock.json", members=fixture["members"])
        group = dict(name="weekly", checked_files=paths, jobs=[
            dict(manager="npm", workspace=update["dep"]["file"].split("/")[0], updates=[update])
            for update in fixture["group"]["updates"]])
        shared = dict(affected_groups={"weekly": paths}, conflicts=[], blockers=["shared_resolution_disabled"])
        before = dict(dependencies=5, warnings=[], groups=[group], workspaces=[dict(owner, shared_lock=shared)])
        after = dict(dependencies=5, warnings=[], groups=[], workspaces=[owner])
        edits = {path: fixture["files"][path].replace("1.1.0", "1.1.1") for path in paths}

        def check(*responses):
            def command(argv, *, input, **kwargs):
                snapshot = json.loads(input)
                self.assertEqual(snapshot["releases"], {"npm:picocolors": ["1.1.1"]})
                self.assertEqual(snapshot["files"]["ui/package.json"], fixture["files"]["ui/package.json"])
                return subprocess.CompletedProcess(argv, 0, json.dumps(next(outputs)).encode(), b"")

            outputs = iter(responses)
            with patch("subprocess.run", side_effect=command):
                oracle.compare_chain_plan("fixture", ".")

        check(before, edits, after)
        with self.assertRaises(ValueError):
            check(dict(before, warnings=["missing releases"]))
        with self.assertRaises(ValueError):
            check(before, {**edits, "ui/package.json": "{}"})
        with self.assertRaises(ValueError):
            check(before, edits, before)

    def test_manifest_order_and_job_binding(self):
        files = oracle.fixture(["packages/**"], oracle.NESTED)
        paths = sorted(set(files) - {"package.json"})
        shared = dict(affected_groups={"tools": paths},
                      blockers=["shared_resolution_disabled", "missing_base_lock"])
        owner = dict(manager="npm", members=paths, shared_lock=shared)
        jobs = [dict(manager="npm", workspace=path.rsplit("/", 1)[0],
                     updates=[dict(dep=dict(file=path))]) for path in paths]
        report = dict(warnings=[], workspaces=[owner], groups=[dict(name="tools", jobs=jobs)])

        def check():
            proc = subprocess.CompletedProcess([], 0, json.dumps(report).encode(), b"")
            with patch("subprocess.run", return_value=proc):
                oracle.compare_plan("cli", files, sorted(oracle.NESTED), ".")

        check()
        jobs[0]["workspace"] = jobs[1]["workspace"]
        with self.assertRaises(ValueError):
            check()

    def test_mismatch_never_prints_process_output(self):
        with patch.object(oracle, "compare_plan", side_effect=ValueError("private-output")):
            with self.assertRaises(oracle.ReplayMismatch) as raised:
                oracle.replay(Path(__file__))
        self.assertEqual(str(raised.exception), "npm workspace replay failed at case 1")

    def test_shrinkwrap_owner_tracks_other_inputs_without_an_extra_job(self):
        files, members = list(oracle.cases())[-1]
        paths = [d + "/package.json" for d in members]
        shared = dict(affected_groups={"tools": paths}, conflicts=["package-lock.json", "yarn.lock"],
                      blockers=["shared_resolution_disabled", "conflicting_locks"])
        owner = dict(manager="npm", members=paths, shared_lock=shared, lockfile="npm-shrinkwrap.json")
        jobs = [dict(manager="npm", workspace=d, updates=[dict(dep=dict(file=d + "/package.json"))])
                for d in members]
        report = dict(warnings=[], workspaces=[owner], groups=[dict(name="tools", jobs=jobs)])

        def check():
            proc = subprocess.CompletedProcess([], 0, json.dumps(report).encode(), b"")
            with patch("subprocess.run", return_value=proc):
                oracle.compare_plan("cli", files, members, ".")

        check()
        owner["lockfile"] = "package-lock.json"
        with self.assertRaises(ValueError):
            check()
        owner["lockfile"] = "npm-shrinkwrap.json"
        shared["conflicts"].pop()
        with self.assertRaises(ValueError):
            check()

    def test_mixed_marker_paths_and_tool_importers(self):
        snapshot, expected = oracle.diagnostic_snapshot()
        roots = ["app/other", "app/u-extra", "app/u", "app/ui"]
        self.assertEqual([len(expected[r][2]["conflicts"]) for r in roots], [4, 4, 6, 4])
        self.assertIsNone(expected["external"][2])
        self.assertIsNone(expected["app"][2])
        self.assertEqual(expected["inventory/current"][2]["blockers"], ["shared_resolution_disabled"])
        for case in ("missing", "duplicate", "mismatched"):
            self.assertEqual(expected["inventory/" + case][2]["blockers"],
                             ["shared_resolution_disabled", "unverified_pnpm_importers"])

        def check(change=None, change_variant=None):
            owners = {r: dict(root=r, manager=m, members=members, shared_lock=shared)
                      for r, (m, members, shared) in expected.items()}
            updates = {}
            for path in snapshot["files"]:
                if "/pnpm-workspace." in path:
                    directory = path.rsplit("/", 1)[0]
                    updates.setdefault(directory, []).append(dict(dep=dict(file=path), next="1.0.1"))
            jobs = [dict(manager="npm", workspace=d, updates=u) for d, u in updates.items()]
            self.assertEqual(len(jobs), 11)
            if change:
                change(owners, jobs)
            report = dict(warnings=[], workspaces=list(owners.values()), groups=[dict(name="tools", jobs=jobs)])
            before = subprocess.CompletedProcess([], 0, json.dumps(report).encode(), b"")
            if change is None:
                # Compare paths separately from affected groups even when
                # the original fixture used the same list for both.
                report = json.loads(before.stdout)
                variant = {row["root"]: row for row in report["workspaces"]}
                for root in roots:
                    conflicts = variant[root]["shared_lock"]["conflicts"]
                    conflicts.insert(0, "app/PNPM-WORKSPACE.YML")
                    if root == "app/u":
                        conflicts.append("app/u/apps/b/YARN.LOCK")
                    if root == "app/ui":
                        conflicts.append("app/ui/NPM-shrinkwrap.json")
                    conflicts.sort()
                current = variant["inventory/current"]["shared_lock"]
                current["conflicts"] = ["inventory/current/PNPM-LOCK.YAML", "inventory/current/PNPM-WORKSPACE.YAML"]
                current["blockers"].append("conflicting_locks")
                if change_variant:
                    change_variant(variant, report["groups"][0]["jobs"])
            after = subprocess.CompletedProcess([], 0, json.dumps(report).encode(), b"")
            with patch("subprocess.run", side_effect=[before, after]):
                self.assertEqual(oracle.compare_diagnostics("cli", "."), 10)

        check()
        for change in (
            lambda o, j: o["app/ui"].update(shared_lock=o["app/u"]["shared_lock"]),
            lambda o, j: o["inventory/missing"].update(shared_lock=dict(
                o["inventory/missing"]["shared_lock"], blockers=["shared_resolution_disabled"])),
            lambda o, j: o["external"].update(shared_lock=o["app/other"]["shared_lock"]),
            lambda o, j: j.append(j[0]),
            lambda o, j: j.pop(),
        ):
            with self.assertRaises(ValueError):
                check(change)
        for change in (
            lambda o, j: o["app/ui"]["shared_lock"]["conflicts"].pop(),
            lambda o, j: o["app/u"]["shared_lock"]["conflicts"].append("App/u/YARN.LOCK"),
            lambda o, j: o["inventory/current"].update(manager="npm"),
            lambda o, j: j.append(j[0]),
        ):
            with self.assertRaises(ValueError):
                check(change_variant=change)
