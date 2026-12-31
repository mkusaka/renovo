"""Check matcher and group probe input handling without a reference checkout."""
import json
import shutil
import subprocess
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from group_case_oracle import BUCKET_PROBE
import matcher_oracle as oracle


class ProbeInput(unittest.TestCase):
    def test_large_nonblocking_stdin(self):
        node = shutil.which("node")
        if not node:
            self.skipTest("Node is unavailable")
        with TemporaryDirectory() as cwd:
            options = dict(cwd=cwd, env={}, capture_output=True, timeout=15, check=True)
            help_text = subprocess.run([node, "--help"], **options).stdout
            permission = next((flag for flag in ("--permission", "--experimental-permission")
                               if flag.encode() in help_text), None)
            if permission is None:
                self.skipTest("Node lacks permission mode")

            # Accessing stdin before the read leaves the pipe nonblocking.
            # Send more than a pipe buffer, including multibyte characters.
            rows = ["x" * 4095 + "\u4f8b"] * 256
            for probe, boundary, field, payload in [
                (oracle.PROBE, "const defaults =", "pathCases", {"pathCases": rows}),
                (BUCKET_PROBE, "const targets =", "cases", rows),
            ]:
                with self.subTest(field=field):
                    prefix, marker, _ = probe.partition(boundary)
                    self.assertTrue(marker)
                    # Keep the real input statement and built-in imports.
                    # No checkout or filesystem permission is needed.
                    reader = "\n".join(line for line in prefix.splitlines()
                                       if "from './lib/" not in line)
                    script = f"void process.stdin.isTTY;\n{reader}\nconsole.log(JSON.stringify({field}));"
                    proc = subprocess.run(
                        [node, permission, "--input-type=module", "-e", script],
                        input=json.dumps(payload, ensure_ascii=False).encode(), **options)
                    self.assertTrue(json.loads(proc.stdout) == rows)


class ManagerCases(unittest.TestCase):
    def test_extract_array_drives_each_manager_through_all_scopes(self):
        names = sorted(oracle.fixture_ids(oracle.ROOT)["Manager"])
        rows = [{"manager": name, "file": f"{name}/manifest", "name": f"{name}-dep"}
                for name in reversed(names)]
        # Keep native registry identity even when the local declaration
        # name differs. PROBE independently checks the real Elm extractor.
        next(row for row in rows if row["manager"] == "elm").update(
            file="elm.json", name="elm/compiler", datasource="github-tags", current="1.2.3")
        with patch.object(oracle.subprocess, "run", return_value=SimpleNamespace(
                stdout=json.dumps(rows).encode())) as run:
            snapshot, selected, scopes = oracle.manager_cases("renovo")
        self.assertEqual(run.call_args.args[0], ["renovo", "extract"])
        self.assertEqual(json.loads(run.call_args.kwargs["input"]), snapshot)
        self.assertEqual(len(selected), 117)
        self.assertEqual(len(scopes), 6)
        elm = next(row for row in selected if row["manager"] == "elm")
        self.assertEqual((elm["name"], elm["depName"]), ("elm/compiler", "elm"))
        self.assertIn({"ignorePaths": [], "ignoreDeps": ["elm"]}, [config["elm"] for config in scopes])
        self.assertNotIn({"ignorePaths": [], "ignoreDeps": ["elm/compiler"]}, [config["elm"] for config in scopes])
        for row in selected:
            options = [config[row["manager"]] for config in scopes]
            self.assertCountEqual(options, [
                {"ignorePaths": []},
                {"ignorePaths": [], "includePaths": ["absent/**"]},
                {"ignorePaths": [], "ignoreDeps": [row.get("depName", row["name"])]},
                {"ignorePaths": [row["file"]]},
                {"ignorePaths": [], "enabled": False},
                {"ignorePaths": [], "enabled": True},
            ])

    def test_elm_both_local_and_registry_ignore_controls_are_required(self):
        snapshot = json.loads((oracle.ROOT / "fixtures/provider-matrix.json").read_bytes())
        current = json.loads(snapshot["files"]["elm.json"])["elm-version"]
        target, = snapshot["releases"]["github-tags:elm/compiler"]
        update = dict(dep=dict(manager="elm", datasource="github-tags", name="elm/compiler",
                               file="elm.json", current=current), next=target)
        kept = dict(dependencies=1, warnings=[], groups=[dict(name="matrix", jobs=[dict(updates=[update])])])
        held = dict(dependencies=1, warnings=[], groups=[])
        def response(value): return SimpleNamespace(stdout=json.dumps(value).encode())
        with patch.object(oracle.subprocess, "run", side_effect=[response(held), response(kept)]) as run:
            self.assertEqual(oracle.compare_elm_aliases("renovo", snapshot, [False, True]), 2)
        bodies = [json.loads(call.kwargs["input"]) for call in run.call_args_list]
        self.assertEqual([json.loads(body["config"])["elm"]["ignoreDeps"] for body in bodies], [["elm"], ["elm/compiler"]])
        self.assertTrue(all(list(body["releases"]) == ["github-tags:elm/compiler"] for body in bodies))
        with self.assertRaises(ValueError):
            oracle.compare_elm_aliases("renovo", snapshot, [True, False])
        with patch.object(oracle.subprocess, "run", side_effect=[response(kept), response(kept)]):
            with self.assertRaises(ValueError): oracle.compare_elm_aliases("renovo", snapshot, [False, True])
        with patch.object(oracle.subprocess, "run", side_effect=[response(held), response(held)]):
            with self.assertRaises(ValueError): oracle.compare_elm_aliases("renovo", snapshot, [False, True])

    def test_presets_reopen_disabled_base_and_keep_child_override(self):
        singles = [["npm"], ["docker-compose", "dockerfile"], ["gomod"], ["meteor"], ["pre-commit"]]
        names = sorted(m for group in singles for m in group)
        rows = [{"manager": name} for name in names + ["nuget", "circleci"]]
        expected = singles + [[m for m in names if m != "dockerfile"], [], names,
                              ["npm"], ["docker-compose", "dockerfile", "npm"], ["circleci", "npm"]]
        def reports():
            for retained in expected:
                updates = [{"dep": {"manager": name}} for name in retained]
                yield SimpleNamespace(stdout=json.dumps(dict(
                    dependencies=123, warnings=[], groups=[dict(jobs=[dict(updates=updates)])])).encode())
        with patch.object(oracle.subprocess, "run", side_effect=reports()) as run:
            oracle.compare_switches("renovo", {}, rows, expected)
        bodies = [json.loads(call.kwargs["input"]) for call in run.call_args_list]
        self.assertEqual(len(bodies), 11)
        self.assertTrue(json.loads(bodies[8]["presets"]["local:base"])["circleci"]["enabled"])
        self.assertEqual(json.loads(bodies[9]["config"])["extends"][-2:], ["docker:disable", ":docker"])
        self.assertTrue(json.loads(bodies[10]["config"])["circleci"]["enabled"])
        self.assertFalse(json.loads(bodies[5]["config"])["dockerfile"]["enabled"])
        self.assertEqual(json.loads(bodies[6]["presets"]["local:base"])["ignorePaths"], ["**"])
        self.assertEqual(json.loads(bodies[7]["config"])["extends"][-1], ":includeNodeModules")
        with self.assertRaises(ValueError):
            oracle.compare_switches("renovo", {}, rows, expected[:-1])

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
                    oracle.reference(".", [], [], "{}")
            self.assertEqual(str(error.exception), f"Matcher reference failed ({category})")


class ValueCases(unittest.TestCase):
    def test_changes_to_selected_files_and_dropped_updates_are_detected(self):
        files = [case["packageFile"] for case in oracle.VALUE_CASES]
        self.assertEqual(len(set(files)), 12)
        rows = [{"dep": {"file": path}} for path in files]
        group = dict(name="selected", jobs=[dict(updates=rows)])
        result = dict(warnings=[], dependencies=12, groups=[group])
        expected = [sorted(files) for _ in oracle.PREDICATES]

        def replay(*args, **kwargs):
            self.assertEqual(sorted(json.loads(kwargs["input"])["files"]), sorted(files))
            return SimpleNamespace(stdout=json.dumps(result).encode())

        with patch.object(oracle.subprocess, "run", side_effect=replay):
            self.assertEqual(oracle.compare_values("renovo", expected), 108)
            group["name"] = "base"
            with self.assertRaises(ValueError):
                oracle.compare_values("renovo", expected)
            group["name"] = "selected"
            rows[0] = rows[1]
            with self.assertRaises(ValueError):
                oracle.compare_values("renovo", expected)
