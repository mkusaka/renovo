"""Test the local worker rehearsal without invoking a container runtime."""
import contextlib
from hashlib import sha256
import json
import os
from pathlib import Path
import platform
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import rehearse_worker_switch as rehearsal
from package import assemble
from verify_preview import MACHINES


class WorkerSwitch(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.env = {f"RENOVO_{manager}_IMAGE": "sha256:" + digit * 64
                    for manager, digit in zip(("NPM", "CARGO", "BUNDLER"), "123")}
        self.env.update(GITHUB_ACTIONS="true", GITHUB_EVENT_NAME="push",
                        GITHUB_REPOSITORY="mkusaka/renovo", GITHUB_SHA="a" * 40,
                        GITHUB_REF="refs/heads/main")

    def test_requires_main_push_and_matching_checkout(self):
        head = subprocess.CompletedProcess([], 0, stdout=b"a" * 40 + b"\n")
        with patch.dict(os.environ, self.env, clear=True), \
                patch("rehearse_worker_switch.subprocess.run", return_value=head) as git:
            rehearsal.trusted_checkout()
            self.assertEqual(git.call_count, 2)
            self.assertIn("fixtures/mixed.json", git.call_args.args[0])
            for key, value in (("GITHUB_REF", "refs/heads/topic"), ("GITHUB_SHA", "b" * 40),
                               ("GITHUB_REPOSITORY", "other/example"),
                               ("GITHUB_EVENT_NAME", "pull_request"), ("GITHUB_ACTIONS", "")):
                with patch.dict(os.environ, {key: value}), self.assertRaises(ValueError):
                    rehearsal.trusted_checkout()

    def test_local_package_requires_source_and_binary_agreement(self):
        lock = '[[package]]\nname="renovo"\nversion="0.1.0"\n'
        machine = MACHINES[platform.machine()]
        elf = b"\x7fELF\x02\x01\x01" + bytes(11) + machine.to_bytes(2, "little")
        data = assemble(elf, lock, b"license", b"readme")
        with contextlib.chdir(self.root), patch("rehearse_worker_switch.build_prefixes", return_value=()):
            dist = Path("target/dist")
            dist.mkdir(parents=True)
            release = Path("target/release/renovo")
            release.parent.mkdir()
            Path("Cargo.lock").write_text(lock)
            Path("LICENSE").write_bytes(b"license")
            Path("README.md").write_bytes(b"readme")
            (dist / "renovo.tar.gz").write_bytes(data)
            (dist / "SHA256SUMS").write_text(sha256(data).hexdigest() + "  renovo.tar.gz\n")
            (dist / "renovo").write_bytes(elf)
            release.write_bytes(elf)
            self.assertEqual(rehearsal.local_build(), elf)
            for path in (release, dist / "renovo", dist / "SHA256SUMS",
                         Path("README.md"), Path("LICENSE"), Path("Cargo.lock")):
                original = path.read_bytes()
                path.write_bytes(original + b"changed")
                with self.assertRaises(ValueError):
                    rehearsal.local_build()
                path.write_bytes(original)

    def test_private_control_switch_requires_both_installed_builds_and_exact_report(self):
        previous, candidate = b"previous", b"candidate"
        before, after = (sha256(data).hexdigest() for data in (previous, candidate))
        for name, data in ((before, previous), (after, candidate)):
            (self.root / name).write_bytes(data)
            (self.root / name).chmod(0o500)
        (self.root / "current").symlink_to(before)
        switch = dict(selections=3, replay_denials=3)
        report = dict(simulated=True, workers=2, denied=4, accepted=1, inspection=dict(
            scopes_checked=2, stale_denials=1, replay_denials=1, dispatch_denials=1,
            invalid_input_denials=4, switch=switch))
        data = json.dumps(report).encode()
        runtime = dict(HOME="/fixture/home", XDG_RUNTIME_DIR="/fixture/runtime")
        with patch.dict(os.environ, dict(runtime, GITHUB_TOKEN="synthetic", HTTPS_PROXY="synthetic"), clear=True), \
                patch.object(rehearsal.subprocess, "run") as child:
            child.return_value = subprocess.CompletedProcess([], 0, data, b"")
            self.assertEqual(rehearsal.private_switch(self.root, candidate), switch)
            args, options = child.call_args
            self.assertEqual(args[0][1:], ["-IB", "scripts/rehearse_private.py", "--binary",
                                           self.root / after, "--previous", self.root / before])
            self.assertEqual(options["env"], dict(runtime, PATH="/usr/bin:/bin", RENOVO_REHEARSAL="podman"))
            self.assertEqual(options["stdin"], subprocess.DEVNULL)
            self.assertTrue(options["check"] and options["capture_output"])
            for out, err in ((data, b"unexpected"), (b"{}", b""),
                             (data.replace(b'"denied": 4', b'"denied": 3'), b""),
                             (data.replace(b'"accepted": 1', b'"accepted": true'), b""),
                             (b'{"extra":1,' + data[1:], b""),
                             (b'{"workers":2,' + data[1:], b"")):
                child.return_value = subprocess.CompletedProcess([], 0, out, err)
                with self.assertRaises(ValueError):
                    rehearsal.private_switch(self.root, candidate)
            child.reset_mock()
            with self.assertRaises(ValueError):
                rehearsal.private_switch(self.root, previous)
            child.assert_not_called()

    def test_distinct_images_and_switch_order(self):
        before, after = b"previous", b"candidate"
        capacities, selected = [], []

        def probe(argv, *, input, **options):
            self.assertEqual(argv[1:], ["sandbox-check", "--policy"])
            deployment = json.loads(input)
            self.assertEqual(deployment["schema"], 1)
            self.assertNotIn("scoped_credentials", deployment)
            runtime = deployment["runtime"]
            self.assertEqual(runtime["schema"], 1)
            managers = runtime["managers"]
            capacities.append(runtime["capacity_mib"])
            if len(managers) == 1:
                self.assertEqual(runtime["capacity_mib"], 256)
                self.assertEqual(set(managers), {"cargo"})
                self.assertEqual(managers["cargo"]["image"], self.env["RENOVO_NPM_IMAGE"])
                self.assertEqual(managers["cargo"]["memory_mib"], 128)
                raise ValueError("fixture tool denial")
            self.assertEqual(len(managers), 3)
            if capacities[-1] == 64:
                raise ValueError("fixture policy denial")
            return b'{"schema":1,"offline":true,"profiles_checked":3}'

        def validate(target, shadow):
            self.assertEqual(shadow, rehearsal.SHADOW)
            selected.append(target.read_bytes())

        denied = subprocess.CompletedProcess([], 1, b"", b"renovo: sandbox policy check failed\n")
        with patch.dict(os.environ, self.env, clear=True), \
                patch("activate.service_uid", return_value=1001), \
                patch("activate.run_probe", side_effect=probe), \
                patch("rehearse_worker_switch.subprocess.run", return_value=denied) as control, \
                patch("rehearse_worker_switch.across_switch", side_effect=lambda _r, _a, _b, move: move()) as readers, \
                patch("rollout_shadow.validate", side_effect=validate):
            with patch.dict(os.environ, {"RENOVO_NPM_IMAGE": self.env["RENOVO_CARGO_IMAGE"]}), \
                    self.assertRaises(ValueError):
                rehearsal.policy(256)
            result = rehearsal.exercise(self.root, before, after)
            self.assertEqual(readers.call_count, 2)
            control.assert_called_once()
            self.assertEqual(json.loads(control.call_args.kwargs["input"])["runtime"]["capacity_mib"], 64)
            self.assertEqual(capacities, [256, 64, 256, 256, 256, 256])
            self.assertEqual(selected, [before, after, after, before])
            self.assertEqual((self.root / "current").read_bytes(), before)
            self.assertEqual(result, dict(profiles=3, shadow_cases=9, live_readers=2, initial=True, denied=True,
                                          upgrade=True, replay=True, rollback=True, wrong_image_denied=True))
            serialized = json.dumps(result)
            for key, value in self.env.items():
                if key.endswith("_IMAGE"):
                    self.assertNotIn(value, serialized)
            self.assertNotIn(str(self.root), serialized)
