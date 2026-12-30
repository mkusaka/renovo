"""Check rehearsal mounts and process isolation without launching either container runtime."""
from contextlib import ExitStack, redirect_stderr, redirect_stdout
import io
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import rehearsal_namespace as namespace


class RehearsalNamespace(unittest.TestCase):
    def setUp(self):
        stack = ExitStack()
        self.addCleanup(stack.close)
        root = Path(stack.enter_context(tempfile.TemporaryDirectory()))
        stack.enter_context(patch.dict(os.environ, {"RENOVO_REHEARSAL": "bubblewrap"}))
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
            self.assertEqual(command[:5], ["/usr/bin/bwrap", "--die-with-parent", "--unshare-pid",
                                           "--unshare-net", "--clearenv"])
            self.assertNotIn("--share-net", command)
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
                raw = namespace.run(self.binary, self.source, tools, args)
                self.assertEqual(raw, b"passed")
                cmd = self.launch.call_args.args[0]
                self.assertFalse(cmd[cmd.index("/exercise.py") - 1].exists())
        self.assertEqual(self.stdout.getvalue(), b"")

    def test_successful_child_cannot_publish_empty_or_excessive_output(self):
        for data in (b"", b"x" * 4097):
            self.launch.return_value = subprocess.CompletedProcess([], 0, data, b"private")
            with self.assertRaises(ValueError):
                namespace.run(self.binary, self.source, ("curl",), ["sha1"])
            self.assertFalse(self.stdout.getvalue())

    def test_only_expected_summary_is_printed_by_each_outer_driver(self):
        def invoke(name, args, expected):
            script = Path(__file__).with_name(name)
            raw = json.dumps(expected, sort_keys=True, indent=2).encode()
            for data in (
                raw, raw + b"\nprivate-marker", raw.replace(b"true", b"1", 1),
                b'{"simulated":true,' + raw[1:],
                json.dumps(dict(expected, unexpected="private-marker")).encode(),
            ):
                self.launch.return_value = subprocess.CompletedProcess([], 0, data, b"private-marker")
                output = io.StringIO()
                argv = [str(script), "--binary", str(self.binary), *args]
                with patch.object(sys, "argv", argv), patch.object(sys, "path", sys.path.copy()), \
                        redirect_stdout(output), redirect_stderr(io.StringIO()) as errors:
                    if data == raw:
                        runpy.run_path(str(script), run_name="__main__")
                        self.assertEqual(json.loads(output.getvalue()), expected)
                        self.assertEqual(output.getvalue().count("\n"), 1)
                    else:
                        with self.assertRaises(SystemExit) as failure:
                            runpy.run_path(str(script), run_name="__main__")
                        self.assertNotIn("private-marker", str(failure.exception))
                        self.assertEqual(output.getvalue(), "")
                    self.assertEqual(errors.getvalue(), "")

        previous = self.binary.with_name("previous")
        previous.write_bytes(b"previous fixture")
        inspection = dict(scopes_checked=2, stale_denials=1, replay_denials=1,
                          dispatch_denials=1, invalid_input_denials=8, busy_ledger_denials=2)
        private = dict(simulated=True, workers=2, denied=4, accepted=1, inspection=inspection)
        invoke("rehearse_private.py", [], private)
        inspection["switch"] = dict(selections=3, replay_denials=3)
        invoke("rehearse_private.py", ["--previous", str(previous)], private)
        writes = {"/git/commits": 1, "/git/refs": 1, "/git/trees": 1, "/pulls": 1}
        for fmt in ("sha1", "sha256"):
            summary = dict(simulated=True, object_format=fmt, clients=7, requests=66, posts=writes,
                           lost_responses=2, recovered=True,
                           acknowledged=dict(clients=2, requests=30, posts=writes),
                           held=dict(clients=79, requests=364, posts={"/pulls": 8}))
            invoke("rehearse_publication.py", ["--object-format", fmt], summary)
            invoke("rehearse_publication.py", ["--object-format", fmt, "--previous", str(previous)],
                   dict(summary, previous_writers=["stage", "draft"]))
            command = self.launch.call_args.args[0]
            self.assertIn("/previous", command)
            self.assertEqual(command[-3:], ["--child", fmt, "--switch"])

    def test_failed_child_has_no_forwarded_output(self):
        self.launch.side_effect = subprocess.CalledProcessError(1, "bwrap", output=b"private")
        with self.assertRaises(subprocess.CalledProcessError):
            namespace.run(self.binary, self.source, ("curl",), [])
        self.launch.assert_called_once()
        cmd = self.launch.call_args.args[0]
        self.assertIn("--unshare-net", cmd)
        self.assertFalse(cmd[cmd.index("/exercise.py") - 1].exists())
        self.assertEqual(self.stdout.getvalue(), b"")

    def test_unknown_runtime_fails_without_fallback(self):
        os.environ["RENOVO_REHEARSAL"] = "other"
        with self.assertRaises(ValueError):
            namespace.run(self.binary, self.source, ("curl",), [])
        self.launch.assert_not_called()

    def test_podman_rootfs_is_private_even_with_restrictive_umask(self):
        runtime = {"HOME": "/fixture/home", "XDG_RUNTIME_DIR": "/fixture/runtime"}
        os.environ.update(runtime, RENOVO_REHEARSAL="podman", PATH="/fixture/bin",
                          DOCKER_HOST="unix:///var/run/docker.sock", CONTAINER_HOST="fixture",
                          GITHUB_TOKEN="fixture-only", HTTPS_PROXY="https://proxy.invalid")
        flags = [
            "--rm", "--network=none", "--http-proxy=false", "--no-hosts", "--read-only",
            "--read-only-tmpfs=false", "--cap-drop=all", "--security-opt=no-new-privileges",
            "--user=65534:65534", "--workdir=/", "--pids-limit=64", "--memory=512m",
            "--timeout=80", "--log-driver=none",
            "--tmpfs=/tmp:rw,nosuid,nodev,noexec,size=64m,mode=1777",
            "--volume=/usr/lib:/usr/lib:ro",
        ]
        if Path("/usr/lib64").is_dir():
            flags.append("--volume=/usr/lib64:/usr/lib64:ro")

        def inspect(command, **options):
            self.assertEqual(options["env"], {"PATH": "/usr/bin:/bin", **runtime})
            self.assertEqual(options["stdin"], subprocess.DEVNULL)
            self.assertTrue(options["capture_output"])
            self.assertEqual(command[:2], ["/usr/bin/podman", "run"])
            boundary = command.index("--rootfs")
            # The exact option set rules out image names, extra volumes,
            # host sockets, writable library mounts and host environment flags.
            self.assertCountEqual(command[2:boundary], flags)
            root = command[boundary + 1]
            self.assertEqual(command[boundary + 2:], ["/usr/bin/python3", "-I", "-B",
                                                     "/exercise.py", "--child", *args])
            self.assertFalse(root.parent.stat().st_mode & 0o077)
            self.assertEqual((root / "lib").readlink(), Path("usr/lib"))
            if Path("/usr/lib64").is_dir():
                self.assertEqual((root / "lib64").readlink(), Path("usr/lib64"))
            for directory in (root, root / "usr", root / "usr/bin", root / "usr/lib"):
                self.assertEqual(directory.stat().st_mode & 0o777, 0o755)
            files = {str(path.relative_to(root)) for path in root.rglob("*") if path.is_file()}
            self.assertEqual(files, {"renovo", "exercise.py", "usr/bin/git", "usr/bin/python3",
                                     *("usr/bin/" + tool for tool in tools)})
            for name in files:
                self.assertEqual((root / name).stat().st_mode & 0o777, 0o555)
            self.assertEqual((root / "renovo").read_bytes(), self.binary.read_bytes())
            self.assertEqual((root / "exercise.py").read_bytes(), self.source.read_bytes())
            for tool in tools:
                self.assertTrue((root / "usr/bin" / tool).samefile(root / "exercise.py"))
            return subprocess.CompletedProcess(command, 0, stdout=b"ok", stderr=b"private")

        self.launch.side_effect = inspect
        previous = os.umask(0o077)
        try:
            for tools, args in [(("curl",), ["sha1"]), (("curl", "podman"), [])]:
                with self.subTest(tools=tools):
                    raw = namespace.run(self.binary, self.source, tools, args)
                    self.assertEqual(raw, b"ok")
                    cmd = self.launch.call_args.args[0]
                    self.assertFalse(cmd[cmd.index("--rootfs") + 1].exists())
        finally:
            os.umask(previous)
        self.assertEqual(self.stdout.getvalue(), b"")

    def test_podman_failure_reports_only_fixed_stage_and_cleans_up(self):
        os.environ["RENOVO_REHEARSAL"] = "podman"
        for status, stage in [(125, "runtime setup"), (126, "command permission"),
                              (127, "missing executable"), (1, "fixture execution")]:
            self.launch.side_effect = subprocess.CalledProcessError(
                status, "private argv", output=b"private output", stderr=b"private diagnostic")
            with self.subTest(status=status), patch.object(namespace.sys, "stderr", io.StringIO()) as errors:
                with self.assertRaises(subprocess.CalledProcessError):
                    namespace.run(self.binary, self.source, ("curl",), [])
                self.assertEqual(errors.getvalue(), f"Rehearsal failed during {stage}\n")
                self.assertEqual(self.stdout.getvalue(), b"")
                cmd = self.launch.call_args.args[0]
                self.assertFalse(cmd[cmd.index("--rootfs") + 1].exists())

    def test_private_exit_codes_report_a_fixed_phase_without_runtime_output(self):
        os.environ["RENOVO_REHEARSAL"] = "podman"
        stages = ["offline route checks", "Docker Hub aliases", "worker source validation",
                  "paired worker accounting", "private approval and dispatch",
                  "npm and Bundler registry routes", "fixture execution"]
        for code, name in enumerate(stages, 71):
            self.launch.side_effect = subprocess.CalledProcessError(
                code, "untrusted arguments", output=b"unexpected content", stderr=b"private")
            with self.subTest(code=code), patch.object(namespace.sys, "stderr", io.StringIO()) as errors:
                with self.assertRaises(subprocess.CalledProcessError):
                    namespace.run(self.binary, self.source, ("curl", "podman"), [])
                self.assertEqual(errors.getvalue(), f"Rehearsal failed during {name}\n")
                self.assertEqual(self.stdout.getvalue(), b"")

    def test_previous_requires_distinct_bounded_files(self):
        other = self.binary.with_name("other")
        for data in (b"", self.binary.read_bytes()):
            other.write_bytes(data)
            with self.assertRaises(ValueError):
                namespace.run(self.binary, self.source, ("curl",), ["--switch"], previous=other)
        with self.assertRaises(ValueError):
            namespace.run(self.binary, self.source, ("curl",), ["--switch"], previous=self.binary)
        self.launch.assert_not_called()

    def test_previous_read_only_in_both_backends(self):
        other = self.binary.with_name("other")
        other.write_bytes(b"previous fixture")

        def inspect(command, **options):
            self.assertEqual(command[-2:], ["--child", "--switch"])
            if "--rootfs" in command:
                root = command[command.index("--rootfs") + 1]
                self.assertIn("--read-only", command)
                self.assertEqual((root / "previous").read_bytes(), other.read_bytes())
                self.assertEqual((root / "previous").stat().st_mode & 0o777, 0o555)
                self.assertNotIn(other, command)
            else:
                i = command.index("/previous")
                self.assertEqual(command[i-2:i], ["--ro-bind", other.resolve()])
            return subprocess.CompletedProcess(command, 0, stdout=b"ok")

        self.launch.side_effect = inspect
        for backend in ("bubblewrap", "podman"):
            os.environ["RENOVO_REHEARSAL"] = backend
            raw = namespace.run(self.binary, self.source, ("curl", "podman"), ["--switch"], previous=other)
            self.assertEqual(raw, b"ok")
        self.assertEqual(self.stdout.getvalue(), b"")
