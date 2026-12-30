"""Exercise the offline inspection sequence without running any tools."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import rehearse_private as rehearsal


class ScopeRecovery(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        root = patch.object(rehearsal, "ROOT", self.root)
        root.start()
        self.addCleanup(root.stop)
        self.control = {}
        for directory in ("output", "launches", "secrets"):
            path = self.root / directory
            path.mkdir()
            self.control[directory] = str(path)
        self.control["policy"] = str(self.root / "grant")
        self.binding = self.root / "secrets" / "only-bundler"
        self.binding.write_bytes(b"bundler")
        self.binding.with_name("only-npm").write_bytes(b"npm")

    def exercise(self, invoke, *, switch=False):
        with patch.object(rehearsal.subprocess, "run", side_effect=invoke):
            return rehearsal.inspect_scopes(self.control, b'{"issued_at":1000}', b"batch", switch=switch)

    def test_switch_uses_same_state_for_each_selection_and_stops_on_replay(self):
        self.control["state"] = str(self.root / "state")
        seen = set()
        selections = []

        def invoke(args, **options):
            control = json.loads(options["input"].split(b"\n", 1)[0])
            self.assertEqual(control["state"], self.control["state"])
            pin = control["policy_sha256"]
            fresh = pin not in seen
            seen.add(pin)
            if args[0] != "/renovo":
                selected = os.readlink(args[0])
                selections.append((selected, fresh))
                if not fresh and accept_replay:
                    fresh = True
            if fresh and self.binding.read_bytes() == b"bundler" and "--check-scopes" in args:
                return subprocess.CompletedProcess(args, 0, b'{"schema":1,"offline":true,"scopes_checked":2}', b"")
            return subprocess.CompletedProcess(args, 1, b"", b"renovo: private artifact batch failed\n")

        accept_replay = False
        self.assertEqual(self.exercise(invoke, switch=True)["switch"], dict(selections=3, replay_denials=3))
        self.assertEqual(selections, [("/previous", True), ("/renovo", False), ("/renovo", True),
                                      ("/previous", False), ("/previous", False), ("/previous", True)])
        seen.clear()
        selections.clear()
        accept_replay = True
        with self.assertRaises(ValueError):
            self.exercise(invoke, switch=True)
        self.assertEqual(len(selections), 2)

    def test_repaired_binding_requires_a_fresh_pin(self):
        seen = set()
        calls = []

        def invoke(args, **options):
            self.assertTrue((self.root / "inspecting").exists())
            self.assertEqual(options["env"], {})
            self.assertTrue(options["capture_output"])
            control, batch = options["input"].split(b"\n", 1)
            self.assertEqual(batch, b"batch")
            control = json.loads(control)
            data = Path(control["policy"]).read_bytes()
            self.assertEqual(json.loads(data)["schema"], 3)
            self.assertEqual(rehearsal.sha256(data).hexdigest(), control["policy_sha256"])
            fresh = data not in seen
            seen.add(data)
            correct = self.binding.read_bytes() == b"bundler"
            check_only = args[2:] == ["--check-scopes"]
            calls.append((fresh, correct, check_only))
            if fresh and correct and check_only:
                return subprocess.CompletedProcess(args, 0, b'{"schema":1,"offline":true,"scopes_checked":2}', b"")
            return subprocess.CompletedProcess(args, 1, b"", b"renovo: private artifact batch failed\n")

        self.assertEqual(self.exercise(invoke), dict(scopes_checked=2, stale_denials=1,
                                                    replay_denials=1, dispatch_denials=1))
        self.assertEqual(calls, [(True, False, True), (False, True, True),
                                 (True, True, True), (True, True, False)])
        self.assertFalse((self.root / "inspecting").exists())

    def test_unexpected_tool_or_private_output_stops_the_rehearsal(self):
        for failure in ("tool", "stdout", "stderr", "artifact", "launch"):
            def invoke(args, **options):
                if failure == "tool":
                    (self.root / "unexpected-tool").touch()
                if failure in ("artifact", "launch"):
                    (self.root / ("output" if failure == "artifact" else "launches") / "marker").touch()
                return subprocess.CompletedProcess(args, 1, b"private" if failure == "stdout" else b"",
                    b"private" if failure == "stderr" else b"renovo: private artifact batch failed\n")

            with self.subTest(failure=failure), self.assertRaisesRegex(ValueError, "^private rehearsal mismatch$"):
                self.exercise(invoke)
            self.assertEqual(self.binding.read_bytes(), b"bundler")
            self.assertFalse((self.root / "inspecting").exists())
            for path in ("inspect-0", "unexpected-tool", "output/marker", "launches/marker"):
                (self.root / path).unlink(missing_ok=True)
