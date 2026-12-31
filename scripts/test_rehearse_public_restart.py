"""Exercise selector identity and restart report comparisons in disposable installations."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import MagicMock, patch

import rehearse_public_restart as restart
from rollout_shadow import PUBLIC_SHADOW_LIMITS, inventory
from upstream import REVISION
from package import assemble


@unittest.skipUnless(sys.platform == "linux", "Linux procfs executable identities")
class PublicRestart(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.builds = (self.root / "before", self.root / "after")
        for build in self.builds:
            build.write_bytes(build.name.encode())
        self.corpus = self.root / "corpus"
        self.corpus.mkdir()
        self.snapshots = []
        for i in range(16):
            data = json.dumps({"case": i}).encode()
            self.snapshots.append(data)
            (self.corpus / f"{i:02}.snapshot.json").write_bytes(data)
            (self.corpus / f"{i:02}.reference.json").write_text(json.dumps(dict(
                schema=1, revision=REVISION, snapshot_sha256=hashlib.sha256(data).hexdigest(),
                groups=[], warnings=[],
            )))
        pin = inventory(self.corpus, *PUBLIC_SHADOW_LIMITS)[0]["sha256"]
        self.enterContext(patch.object(restart, "PUBLIC_SHADOW_PIN", pin))
        self.enterContext(patch.object(restart.activate, "service_uid", return_value=1000))
        self.enterContext(patch("rollout_shadow.validate"))
        self.scratch = self.root / "scratch"
        self.scratch.mkdir()
        self.output = b'{"schema":1,"groups":[],"warnings":[]}'
        self.calls = []

    def native_probe(self, *, streaming=False):
        # The selected image is a native test executable, not a copied
        # platform applet. Its behavior must be independent of argv[0],
        # distribution wrappers and library lookup relative to an applet.
        compiler = shutil.which("cc")
        self.assertIsNotNone(compiler, "Linux restart tests require a native C compiler")
        body = ("const char bytes[8192] = {0};"
                "for (;;) { if (write(STDOUT_FILENO, bytes, sizeof bytes) < 0) return 1; }"
                if streaming else "for (;;) pause();")
        source = "#include <unistd.h>\nint main(void) {" + body + "}\n"
        executable = self.root / "native-probe"
        build = subprocess.run([compiler, "-std=c99", "-Wall", "-Wextra", "-Werror",
                                "-x", "c", "-", "-o", str(executable)],
                               input=source.encode(), capture_output=True, timeout=30)
        self.assertEqual(build.returncode, 0, build.stderr.decode(errors="replace"))
        return executable.read_bytes()

    def answer(self, root, selected, data):
        self.assertEqual(restart.activate.current(root), selected)
        self.calls.append((root, selected, data))
        return self.output

    def trial(self):
        return restart.rehearse(*self.builds, self.corpus, self.scratch)

    def test_fresh_calls_follow_the_three_verified_selections(self):
        with patch.object(restart, "run_selected", side_effect=self.answer):
            report = self.trial()
        self.assertEqual(report, dict(schema=1, cases=16, fresh_processes=48, verified_selections=3,
                                      rollback_exact_reports=16, upgrade_exact_reports=16))
        before, after = (hashlib.sha256(build.read_bytes()).hexdigest() for build in self.builds)
        self.assertEqual([(key, data) for _, key, data in self.calls],
                         [(key, data) for key in (before, after, before) for data in self.snapshots])
        self.assertFalse(list(self.scratch.iterdir()))

    def test_normalized_rollback_reports_must_match_the_original_bytes(self):
        def report(root, key, data):
            output = self.answer(root, key, data)
            return output + b"\n" if len(self.calls) == 33 else output

        with patch.object(restart, "run_selected", side_effect=report), self.assertRaises(ValueError):
            self.trial()
        self.assertEqual(len(self.calls), 48)
        self.assertFalse(list(self.scratch.iterdir()))

    def test_rejects_corpus_drift_after_the_last_restart(self):
        def report(root, key, data):
            output = self.answer(root, key, data)
            if len(self.calls) == 48:
                (self.corpus / "00.snapshot.json").write_bytes(b"{}")
            return output

        with patch.object(restart, "run_selected", side_effect=report), self.assertRaises(ValueError):
            self.trial()
        self.assertFalse(list(self.scratch.iterdir()))

    def test_open_process_uses_its_original_report_across_both_switches(self):
        changes = []

        def answer(root, key, data, *, transition=None, successor=None):
            output = self.answer(root, key, data)
            if transition is not None:
                changes.append((key, successor))
                transition()
                self.assertEqual(restart.activate.current(root), successor)
            return output

        with patch.object(restart, "run_selected", side_effect=answer):
            result = restart.rehearse(*self.builds, self.corpus, self.scratch, overlap=True)
        self.assertEqual(result["overlap_exact_reports"], 2)
        self.assertEqual(len(self.calls), 50)
        before, after = (hashlib.sha256(build.read_bytes()).hexdigest() for build in self.builds)
        self.assertEqual(changes, [(before, after), (after, before)])

    def test_changed_report_from_open_process_stops_the_restart(self):
        def changed(root, key, data, *, transition=None, successor=None):
            output = self.answer(root, key, data)
            if transition is not None:
                transition()
                return output + b" "
            return output

        with patch.object(restart, "run_selected", side_effect=changed), self.assertRaises(ValueError):
            restart.rehearse(*self.builds, self.corpus, self.scratch, overlap=True)
        self.assertEqual(len(self.calls), 17)
        self.assertFalse(list(self.scratch.iterdir()))

    def test_image_rechecked_after_switch_before_input(self):
        install = self.scratch / "install"
        install.mkdir(mode=0o700)
        first = restart.activate.switch(install, "empty", b"first")["current"]
        second = hashlib.sha256(b"second").hexdigest()
        child = MagicMock(pid=123, returncode=None)
        with patch.object(restart.subprocess, "Popen", return_value=child), \
                patch.object(Path, "samefile", side_effect=[True, False]) as image, \
                patch.object(os, "killpg") as kill, \
                patch("activate.selectors.DefaultSelector") as events, self.assertRaises(ValueError):
            restart.run_selected(install, first, b"{}", successor=second,
                                 transition=lambda: restart.activate.switch(install, first, b"second"))
        self.assertEqual(image.call_count, 2)
        events.assert_not_called()
        kill.assert_called_once_with(child.pid, signal.SIGKILL)
        child.wait.assert_called_once_with(timeout=5)

    def test_package_mismatch_prevents_activation(self):
        dist = self.root / "dist"
        dist.mkdir()
        (dist / "renovo.tar.gz").write_bytes(b"archive")
        (dist / "SHA256SUMS").write_bytes(b"manifest")
        with patch.object(restart, "build_prefixes", return_value=set()), \
                patch.object(restart, "verify_stream", return_value={"binary_sha256": "0" * 64}) as verify, \
                patch.object(restart.activate, "switch_stream") as switch, self.assertRaises(ValueError):
            restart.rehearse(*self.builds, self.corpus, self.scratch, packages=(dist, dist))
        verify.assert_called_once()
        switch.assert_not_called()

    def test_receipts_rechecked_after_rollback(self):
        old, new = dict(archive_sha256="previous"), dict(archive_sha256="candidate")
        with patch.object(restart, "run_selected", side_effect=self.answer), \
                patch.object(restart, "package_receipt", side_effect=[old, new, old, new]) as check:
            report = restart.rehearse(*self.builds, self.corpus, self.scratch, packages=("old", "new"))
        self.assertEqual(report["local_previews"], dict(previous=old, candidate=new))
        self.assertEqual([call.args[0] for call in check.call_args_list], ["old", "new"] * 2)
        with patch.object(restart, "run_selected", side_effect=self.answer), \
                patch.object(restart, "package_receipt", side_effect=[old, new, old, old]), \
                self.assertRaises(ValueError):
            restart.rehearse(*self.builds, self.corpus, self.scratch, packages=("old", "new"))
        self.assertFalse(list(self.scratch.iterdir()))

    def reviewed_preview(self, name, executable, format):
        root = self.root / name
        root.mkdir()
        env = {"PATH": os.environ.get("PATH", os.defpath), "LC_ALL": "C",
               "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull}

        def git(*args):
            return subprocess.run(["git", "-C", str(root), *args], env=env,
                                  capture_output=True, check=True, timeout=15).stdout

        git("init", "--quiet", "--object-format=" + format)
        license_text, readme, lock = Path("LICENSE").read_bytes(), name.encode(), Path("Cargo.lock").read_bytes()
        for filename, data in zip(("LICENSE", "README.md", "Cargo.lock"), (license_text, readme, lock), strict=True):
            (root / filename).write_bytes(data)
        git("add", "--", "LICENSE", "README.md", "Cargo.lock")
        git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
            "commit", "--quiet", "-m", name)
        revision = git("rev-parse", "HEAD").strip().decode("ascii")
        binary = self.root / (name + "-binary")
        binary.write_bytes(executable)
        dist = root / "dist"
        dist.mkdir()
        archive = assemble(executable, lock.decode("utf-8"), license_text, readme)
        approved = hashlib.sha256(archive).hexdigest()
        (dist / "renovo.tar.gz").write_bytes(archive)
        (dist / "SHA256SUMS").write_text(approved + "  renovo.tar.gz\n")
        return binary, dist, (root, revision, approved)

    def test_distinct_pinned_sources_verify_with_real_native_previews_before_and_after(self):
        old = self.reviewed_preview("old", self.native_probe(), "sha1")
        new = self.reviewed_preview("new", self.native_probe(streaming=True), "sha256")
        binaries, dists, sources = zip(old, new, strict=True)
        with patch.object(restart, "build_prefixes", return_value=set()), \
                patch.object(restart, "run_selected", side_effect=self.answer):
            report = restart.rehearse(*binaries, self.corpus, self.scratch, packages=dists,
                                      package_sources=sources)
        for key, source, binary in zip(("previous", "candidate"), sources, binaries, strict=True):
            receipt = report["local_previews"][key]
            self.assertEqual(receipt["source_revision"], source[1])
            self.assertEqual(receipt["archive_sha256"], source[2])
            self.assertEqual(receipt["binary_sha256"], hashlib.sha256(binary.read_bytes()).hexdigest())
            self.assertRegex(receipt["glibc_max"], r"^[0-9]+\.[0-9]+(?:\.[0-9]+)?$")
            self.assertIs(type(receipt["requires_dt_relr"]), bool)
        self.assertEqual(report["rollback_exact_reports"], 16)
        self.assertFalse(list(self.scratch.iterdir()))

        old_root, old_revision, old_pin = sources[0]
        new_root, new_revision, new_pin = sources[1]
        for forged in ((new_root, old_revision, old_pin),
                       (new_root, new_revision, old_pin),
                       (old_root, old_revision, new_pin)):
            with self.subTest(revision=forged[1], pin=forged[2]), \
                    patch.object(restart, "build_prefixes", return_value=set()):
                with self.assertRaises(ValueError):
                    restart.package_receipt(dists[0], binaries[0],
                                            hashlib.sha256(binaries[0].read_bytes()).hexdigest(), forged)
                with patch.object(restart.activate, "switch_stream") as switch, self.assertRaises(ValueError):
                    restart.rehearse(*binaries, self.corpus, self.scratch, packages=dists,
                                      package_sources=(forged, sources[1]))
                switch.assert_not_called()

    def test_source_metadata_comes_from_the_reviewed_git_object_not_mutable_worktree(self):
        binary, dist, source = self.reviewed_preview("preview", self.native_probe(), "sha256")
        root, revision, _ = source
        # A later worktree document is not the bytes of the reviewed revision.
        (root / "README.md").write_bytes(b"later uncommitted text")
        with patch.object(restart, "build_prefixes", return_value=set()):
            receipt = restart.package_receipt(dist, binary, hashlib.sha256(binary.read_bytes()).hexdigest(), source)
        self.assertEqual(receipt["source_revision"], revision)

    def test_repeat_requires_paired_packages_and_overlap(self):
        with patch.object(restart, "rehearse") as rehearse:
            for cycles, packages, overlap in [(0, (), True), (21, (), True), (True, (), True),
                                               (2, None, True), (2, ("a", "b"), False)]:
                with self.assertRaises(ValueError):
                    restart.repeat(MagicMock(cycles=cycles, packages=packages, overlap=overlap))
            rehearse.assert_not_called()

    def test_repeat_rejects_drift_and_remaining_children(self):
        args = MagicMock(cycles=2, packages=("a", "b"), overlap=True)
        with patch.object(restart, "rehearse", side_effect=[{"ok": 1}, {"ok": 2}]), \
                patch.object(os, "waitid", side_effect=ChildProcessError), self.assertRaises(ValueError):
            restart.repeat(args)
        with patch.object(restart, "rehearse", return_value={"ok": 1}), \
                patch.object(os, "waitid", return_value=None), self.assertRaises(ValueError):
            restart.repeat(args)
        with patch.object(restart, "rehearse", return_value={"ok": 1}), \
                patch.object(os, "listdir", side_effect=[[], ["leak"]]), self.assertRaises(ValueError):
            restart.repeat(args)

    def test_repeat_keeps_the_single_cycle_format(self):
        args = MagicMock(cycles=1, packages=None, overlap=False)
        with patch.object(restart, "rehearse", return_value={"ok": 1}):
            self.assertEqual(restart.repeat(args), {"ok": 1})
            args.cycles, args.packages, args.overlap = 2, ("a", "b"), True
            with patch.object(os, "waitid", side_effect=ChildProcessError):
                report = restart.repeat(args)
            self.assertEqual(report["cycles"], 2)
            self.assertEqual(report["per_cycle"], {"ok": 1})

    def test_deadline_kills_and_reaps_child_that_does_not_read_stdin(self):
        install = self.scratch / "install"
        install.mkdir(mode=0o700)
        selected = restart.activate.switch(install, "empty", self.native_probe())["current"]
        launch = subprocess.Popen
        children = []

        def blocked(argv, **kwargs):
            self.assertEqual(argv, [install / "current", "plan"])
            child = launch(argv, **kwargs)
            children.append(child)
            return child

        with patch.object(restart.subprocess, "Popen", side_effect=blocked), \
                patch.object(restart, "PROCESS_SECONDS", 0.05), \
                self.assertRaises(subprocess.TimeoutExpired):
            restart.run_selected(install, selected, bytes(2 << 20))
        [child] = children
        self.assertEqual(child.returncode, -signal.SIGKILL)
        self.assertTrue(child.stdin.closed and child.stdout.closed and child.stderr.closed)
        with self.assertRaises(ChildProcessError):
            os.waitpid(child.pid, os.WNOHANG)
        self.assertEqual(restart.activate.current(install), selected)

    def test_expired_overlap_reaps_old_process_and_requires_observed_selection_for_rollback(self):
        install = self.scratch / "install"
        install.mkdir(mode=0o700)
        old = self.native_probe()
        selected = restart.activate.switch(install, "empty", old)["current"]
        candidate = b"next synthetic selection"
        successor = hashlib.sha256(candidate).hexdigest()
        launch = subprocess.Popen
        children = []

        def blocked(argv, **kwargs):
            self.assertEqual(argv, [install / "current", "plan"])
            child = launch(argv, **kwargs)
            children.append(child)
            return child

        def transition():
            receipt = restart.activate.switch(install, selected, candidate)
            self.assertEqual(receipt, {"previous": selected, "current": successor})

        # Model the time budget being exhausted by a completed synchronous
        # switch. The installed executable and child process are real.
        with patch.object(restart.subprocess, "Popen", side_effect=blocked), \
                patch.object(restart.activate.time, "monotonic", side_effect=[0.0, 1.0]), \
                patch.object(restart, "PROCESS_SECONDS", 0.05), \
                self.assertRaises(subprocess.TimeoutExpired):
            restart.run_selected(install, selected, b"{}", transition=transition, successor=successor)
        [child] = children
        self.assertEqual(child.returncode, -signal.SIGKILL)
        self.assertTrue(child.stdin.closed and child.stdout.closed and child.stderr.closed)
        with self.assertRaises(ChildProcessError):
            os.waitpid(child.pid, os.WNOHANG)

        # A failed planner report does not undo the already completed
        # selection change or give permission for a stale retry.
        self.assertEqual(restart.activate.current(install), successor)
        with patch.object(restart.subprocess, "Popen") as spawn, self.assertRaises(ValueError):
            restart.run_selected(install, selected, b"{}")
        spawn.assert_not_called()
        self.assertEqual(restart.activate.switch(install, successor, old),
                         {"previous": successor, "current": selected})
        self.assertEqual(restart.activate.current(install), selected)

    def test_output_limit_stops_and_reaps_a_streaming_child(self):
        install = self.scratch / "install"
        install.mkdir(mode=0o700)
        selected = restart.activate.switch(install, "empty", self.native_probe(streaming=True))["current"]
        launch = subprocess.Popen
        children = []

        def streaming(argv, **kwargs):
            self.assertEqual(argv, [install / "current", "plan"])
            child = launch(argv, **kwargs)
            children.append(child)
            return child

        read = os.read
        read_sizes = []

        def observe_read(fd, size):
            read_sizes.append(size)
            return read(fd, size)

        with patch.object(restart.subprocess, "Popen", side_effect=streaming), \
                patch.object(restart, "OUTPUT_LIMIT", 4096), \
                patch.object(os, "read", side_effect=observe_read), self.assertRaises(ValueError):
            restart.run_selected(install, selected, b"{}")
        [child] = children
        self.assertIn(4097, read_sizes)
        self.assertEqual(child.returncode, -signal.SIGKILL)
        self.assertTrue(child.stdin.closed and child.stdout.closed and child.stderr.closed)
        with self.assertRaises(ChildProcessError):
            os.waitpid(child.pid, os.WNOHANG)
        self.assertEqual(restart.activate.current(install), selected)

    def test_wrong_process_image_stops_the_child_before_feeding_input(self):
        install = self.scratch / "install"
        install.mkdir(mode=0o700)
        selected = restart.activate.switch(install, "empty", b"first")["current"]
        child = MagicMock()
        child.pid = 123
        child.returncode = None
        with patch.object(restart.subprocess, "Popen", return_value=child) as spawn, \
                patch.object(Path, "samefile", return_value=False) as image, \
                patch.object(os, "killpg") as kill, \
                patch("activate.selectors.DefaultSelector") as events, self.assertRaises(ValueError):
            restart.run_selected(install, selected, b"{}")
        self.assertEqual(spawn.call_args.args[0], [install / "current", "plan"])
        image.assert_called_once_with(install / selected)
        events.assert_not_called()
        kill.assert_called_once_with(child.pid, signal.SIGKILL)
        child.wait.assert_called_once_with(timeout=5)


if __name__ == "__main__":
    unittest.main()
