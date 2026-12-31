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
        executable = shutil.which("sleep")
        if not executable:
            self.skipTest("need a native sleep executable")
        install = self.scratch / "install"
        install.mkdir(mode=0o700)
        selected = restart.activate.switch(install, "empty", Path(executable).read_bytes())["current"]
        launch = subprocess.Popen
        children = []

        def blocked(argv, **kwargs):
            self.assertEqual(argv, [install / "current", "plan"])
            # Multicall coreutils selects the applet from argv[0]. Execute the
            # installed image while retaining the fixture's applet identity.
            child = launch(["sleep", "300"], executable=argv[0], **kwargs)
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

    def test_output_limit_stops_and_reaps_a_streaming_child(self):
        executable = shutil.which("yes")
        if not executable:
            self.skipTest("need a native yes executable")
        install = self.scratch / "install"
        install.mkdir(mode=0o700)
        selected = restart.activate.switch(install, "empty", Path(executable).read_bytes())["current"]
        launch = subprocess.Popen
        children = []

        def streaming(argv, **kwargs):
            self.assertEqual(argv, [install / "current", "plan"])
            # Preserve the applet name without bypassing the selected image.
            child = launch(["yes"], executable=argv[0], **kwargs)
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
