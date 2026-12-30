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
        with patch.object(oracle.subprocess, "run", return_value=SimpleNamespace(
                stdout=json.dumps(rows).encode())) as run:
            snapshot, selected, scopes = oracle.manager_cases("renovo")
        self.assertEqual(run.call_args.args[0], ["renovo", "extract"])
        self.assertEqual(json.loads(run.call_args.kwargs["input"]), snapshot)
        self.assertEqual(len(selected), 117)
        self.assertEqual(len(scopes), 6)
        for row in selected:
            options = [config[row["manager"]] for config in scopes]
            self.assertCountEqual(options, [
                {"ignorePaths": []},
                {"ignorePaths": [], "includePaths": ["absent/**"]},
                {"ignorePaths": [], "ignoreDeps": [row["name"]]},
                {"ignorePaths": [row["file"]]},
                {"ignorePaths": [], "enabled": False},
                {"ignorePaths": [], "enabled": True},
            ])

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
                    oracle.reference(".", [], [])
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
