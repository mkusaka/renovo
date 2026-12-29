"""Check rehearsal mounts and process isolation without launching bubblewrap."""
from contextlib import ExitStack
import io
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import rehearsal_namespace as namespace


class RehearsalNamespace(unittest.TestCase):
    def setUp(self):
        stack = ExitStack()
        self.addCleanup(stack.close)
        root = Path(stack.enter_context(tempfile.TemporaryDirectory()))
        self.source = root / "driver.py"
        self.source.write_bytes(b"#!/usr/bin/python3 -I\n")
        self.binary = root / "renovo"
        self.binary.write_bytes(b"fixture")
        self.stdout = io.BytesIO()
        stack.enter_context(patch.object(namespace.sys, "platform", "linux"))
        stack.enter_context(patch.object(namespace.sys, "stdout", buffer=self.stdout))
        self.uid = stack.enter_context(patch.object(namespace.os, "getuid", return_value=1000, create=True))
        self.launch = stack.enter_context(patch.object(namespace.subprocess, "run"))

    def test_rejects_unknown_duplicate_and_empty_tool_sets(self):
        for tools in ((), ("curl", "curl"), ("git",), ("curl", "../podman"), ("/usr/bin/curl",)):
            with self.subTest(tools=tools), self.assertRaises(ValueError):
                namespace.run(self.binary, self.source, tools, [])
        self.launch.assert_not_called()

    def test_linux_nonroot_only(self):
        with patch.object(namespace.sys, "platform", "darwin"), self.assertRaises(ValueError):
            namespace.run(self.binary, self.source, ("curl",), [])
        self.uid.return_value = 0
        with self.assertRaises(ValueError):
            namespace.run(self.binary, self.source, ("curl",), [])
        self.launch.assert_not_called()

    def test_invalid_build_does_not_launch(self):
        self.binary.write_bytes(b"")
        with self.assertRaises(ValueError):
            namespace.run(self.binary, self.source, ("curl",), [])
        with self.binary.open("wb") as output:
            output.truncate((64 << 20) + 1)
        with self.assertRaises(ValueError):
            namespace.run(self.binary, self.source, ("curl",), [])
        with self.assertRaises(ValueError):
            namespace.run(self.binary.parent, self.source, ("curl",), [])
        self.launch.assert_not_called()

    def test_tool_mounts_and_driver_use_one_private_copy(self):
        def inspect(command, **options):
            self.assertEqual(options, dict(stdin=subprocess.DEVNULL, env={}, capture_output=True,
                                           timeout=90, check=True))
            self.assertEqual(command[:4], ["/usr/bin/bwrap", "--die-with-parent", "--unshare-pid", "--clearenv"])
            self.assertNotIn("--setenv", command)
            self.assertIn(["--tmpfs", "/tmp"], [command[i:i+2] for i in range(len(command))])
            mounts = {command[i+2]: command[i+1] for i, arg in enumerate(command) if arg == "--ro-bind"}
            self.assertEqual(mounts["/renovo"], self.binary.resolve())
            self.assertEqual(mounts["/usr/bin/python3"], "/usr/bin/python3")
            self.assertEqual(mounts["/usr/bin/git"], "/usr/bin/git")
            self.assertNotIn("/usr/bin", mounts)
            mock = mounts["/exercise.py"]
            self.assertNotEqual(mock, self.source)
            self.assertEqual(mock.read_bytes(), self.source.read_bytes())
            self.assertEqual(mock.stat().st_mode & 0o777, 0o500)
            for name in ("curl", "podman"):
                if name in tools:
                    self.assertEqual(mounts["/usr/bin/" + name], mock)
                else:
                    self.assertNotIn("/usr/bin/" + name, mounts)
            tail = ["/usr/bin/python3", "-I", "-B", "/exercise.py", "--child", *args]
            self.assertEqual(command[-len(tail):], tail)
            return subprocess.CompletedProcess(command, 0, stdout=b"passed", stderr=b"private")

        self.launch.side_effect = inspect
        for tools, args in [(("curl",), ["sha256"]), (("curl", "podman"), [])]:
            with self.subTest(tools=tools):
                namespace.run(self.binary, self.source, tools, args)
                cmd = self.launch.call_args.args[0]
                self.assertFalse(cmd[cmd.index("/exercise.py") - 1].exists())
        self.assertEqual(self.stdout.getvalue(), b"passedpassed")

    def test_failed_child_has_no_forwarded_output(self):
        self.launch.side_effect = subprocess.CalledProcessError(1, "bwrap", output=b"private")
        with self.assertRaises(subprocess.CalledProcessError):
            namespace.run(self.binary, self.source, ("curl",), [])
        cmd = self.launch.call_args.args[0]
        self.assertFalse(cmd[cmd.index("/exercise.py") - 1].exists())
        self.assertEqual(self.stdout.getvalue(), b"")
