"""Public rehearsal input checks, without a container runtime or candidate builds."""
from contextlib import ExitStack
import errno
import io
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import rehearse_activation

from rehearse_activation import public_inputs


RECEIPT_BOUNDARY = """
import io
import json
import os
from pathlib import Path
import sys
from unittest.mock import patch

from activate import switch_stream
from release_checks import check
from test_release_checks import ReleaseChecks

root = Path(sys.argv[1])
before, candidate, boundary = sys.argv[2:]
observations = ReleaseChecks()
observations.setUp()
replace = os.replace
sync = os.fsync

def replace_selector(source, destination):
    if boundary == "before rename":
        os._exit(71)
    replace(source, destination)
    if boundary == "after rename":
        os._exit(72)

def sync_selection(fd):
    sync(fd)
    if boundary == "after sync" and os.readlink(root / "current") == candidate:
        assert os.path.samestat(os.fstat(fd), root.stat())
        os._exit(73)

with patch("activate.validate_deployment"), patch("activate.service_uid"), \
        patch("rollout_shadow.validate", return_value={"cases": 16}), \
        patch("release_checks.check", side_effect=lambda rev: check(rev, observations.fetch)), \
        patch("activate.os.replace", side_effect=replace_selector), \
        patch("activate.os.fsync", side_effect=sync_selection):
    receipt = switch_stream(root, before, io.BytesIO(b"candidate"), len(b"candidate"), candidate,
                            policy=object(), shadow=object(), promote=observations.sha)
if boundary != "complete":
    raise AssertionError("the requested interruption point was not reached")
print(json.dumps(receipt))
"""


@unittest.skipUnless(sys.platform == "linux", "Linux activation")
class ReleaseRecovery(unittest.TestCase):
    def test_skipped_public_replay_preserves_install_and_can_retry(self):
        from activate import current, switch, switch_stream
        from release_checks import REQUIRED_STEPS, check_steps

        required = REQUIRED_STEPS["compare"]
        revision = "1" * 40
        candidate = b"candidate"
        digest = rehearse_activation.digest(candidate)
        observations = []
        skip_public = True

        def shadow(_target, _approval):
            observations.append("shadow")
            return {"cases": 16}

        def review(rev):
            observations.append("review")
            self.assertEqual(rev, revision)
            check_steps("compare", rehearse_activation.rehearsal_steps(required, skip_public_replay=skip_public))
            return {"revision": rev}

        with TemporaryDirectory() as directory:
            install = Path(directory)
            previous = switch(install, "empty", b"previous")["current"]
            with patch("activate.validate_deployment"), patch("activate.service_uid"), \
                    patch("rollout_shadow.validate", side_effect=shadow), patch("release_checks.check", side_effect=review):
                with self.assertRaises(ValueError):
                    switch_stream(install, previous, io.BytesIO(candidate), len(candidate), digest,
                                  policy=object(), shadow=object(), promote=revision)
                self.assertEqual(current(install), previous)
                self.assertEqual((install / digest).read_bytes(), candidate)
                self.assertEqual(list(install.glob("pending-*")), [])
                skip_public = False
                receipt = switch_stream(install, previous, io.BytesIO(candidate), len(candidate), digest,
                                        policy=object(), shadow=object(), promote=revision)
                self.assertEqual(receipt["shadow"], {"cases": 16})
                self.assertEqual(receipt["checks"], {"revision": revision})
                self.assertEqual(current(install), digest)
        self.assertEqual(observations, ["shadow", "review", "shadow", "review"])


    def test_unconfirmed_promotion_rechecks_main_before_acknowledging_retry(self):
        from activate import current, switch, switch_stream
        from release_checks import check
        from test_release_checks import ReleaseChecks

        observations = ReleaseChecks()
        observations.setUp()
        revision = observations.sha
        candidate = b"candidate"
        selected = rehearse_activation.digest(candidate)
        sync = os.fsync

        with TemporaryDirectory() as directory:
            install = Path(directory)
            previous = switch(install, "empty", b"previous")["current"]

            def promote(expected):
                return switch_stream(install, expected, io.BytesIO(candidate), len(candidate),
                                     selected, policy=object(), shadow=object(), promote=revision)

            def fail_after_rename(fd):
                if current(install) == selected:
                    self.assertTrue(os.path.samestat(os.fstat(fd), install.stat()))
                    raise OSError("selection sync unavailable")
                sync(fd)

            with patch("activate.validate_deployment"), patch("activate.service_uid"), \
                    patch("rollout_shadow.validate", return_value={"cases": 16}) as shadow, \
                    patch("release_checks.check", side_effect=lambda rev: check(rev, observations.fetch)) as review:
                with patch("activate.os.fsync", side_effect=fail_after_rename):
                    with self.assertRaisesRegex(OSError, "selection sync unavailable"):
                        promote(previous)
                self.assertEqual(current(install), selected)
                self.assertFalse(list(install.glob("pending-*")))
                shadow.assert_called_once()
                review.assert_called_once_with(revision)

                with self.assertRaises(ValueError):
                    promote(previous)
                shadow.assert_called_once()
                review.assert_called_once_with(revision)

                observations.main["object"]["sha"] = "e" * 64
                with self.assertRaises(ValueError):
                    promote(selected)
                self.assertEqual(current(install), selected)
                self.assertEqual(shadow.call_count, 2)
                self.assertEqual(review.call_count, 2)

                observations.main["object"]["sha"] = revision
                with patch("activate.os.replace", side_effect=AssertionError("unexpected rename")):
                    receipt = promote(selected)
                self.assertEqual(receipt["previous"], selected)
                self.assertEqual(receipt["current"], selected)
                self.assertEqual(receipt["checks"]["revision"], revision)
                self.assertEqual(receipt["shadow"], {"cases": 16})
                self.assertEqual(shadow.call_count, 3)
                self.assertEqual(review.call_count, 3)
                self.assertEqual(current(install), selected)
                self.assertFalse(list(install.glob("pending-*")))


    def test_receipt_loss_boundaries_require_fresh_expected_selection_and_review(self):
        from activate import current, switch, switch_stream
        from release_checks import check
        from test_release_checks import ReleaseChecks

        observations = ReleaseChecks()
        observations.setUp()
        revision = observations.sha
        candidate = rehearse_activation.digest(b"candidate")
        for boundary, code in (("before rename", 71), ("after rename", 72),
                               ("after sync", 73), ("complete", 0)):
            with self.subTest(boundary=boundary), TemporaryDirectory() as directory:
                install = Path(directory)
                before = switch(install, "empty", b"previous")["current"]
                process = subprocess.run(
                    [sys.executable, "-B", "-c", RECEIPT_BOUNDARY,
                     str(install), before, candidate, boundary],
                    cwd=Path(__file__).resolve().parent, env={},
                    capture_output=True, timeout=15,
                )
                self.assertEqual(process.returncode, code, process.stderr)
                self.assertFalse(process.stderr)
                if boundary == "complete":
                    receipt = json.loads(process.stdout)
                    self.assertEqual((receipt["previous"], receipt["current"]), (before, candidate))
                    self.assertEqual(receipt["checks"]["revision"], revision)
                    self.assertEqual(receipt["shadow"], {"cases": 16})
                else:
                    self.assertEqual(process.stdout, b"")
                selected = before if boundary == "before rename" else candidate
                stale = candidate if selected == before else before
                self.assertEqual(current(install), selected)
                self.assertEqual((install / candidate).read_bytes(), b"candidate")
                pending = list(install.glob("pending-*"))
                self.assertEqual(len(pending), int(boundary == "before rename"))
                if pending:
                    self.assertEqual(os.readlink(pending[0]), candidate)

                def promote(expected, binary):
                    return switch_stream(install, expected, io.BytesIO(binary), len(binary),
                                         rehearse_activation.digest(binary), policy=object(),
                                         shadow=object(), promote=revision)

                with patch("activate.validate_deployment"), patch("activate.service_uid"), \
                        patch("rollout_shadow.validate", return_value={"cases": 16}) as shadow, \
                        patch("release_checks.check", side_effect=lambda rev: check(rev, observations.fetch)) as review:
                    with self.assertRaises(ValueError):
                        promote(stale, b"candidate")
                    shadow.assert_not_called()
                    review.assert_not_called()
                    self.assertEqual(current(install), selected)

                    third = rehearse_activation.digest(b"third")
                    self.assertEqual(promote(selected, b"third")["current"], third)
                    with self.assertRaises(ValueError):
                        promote(selected, b"candidate")
                    self.assertEqual(current(install), third)
                    shadow.assert_called_once()
                    review.assert_called_once_with(revision)

                    recovered = promote(third, b"candidate")
                    self.assertEqual((recovered["previous"], recovered["current"]), (third, candidate))
                    self.assertEqual(recovered["checks"]["revision"], revision)
                    self.assertEqual(recovered["shadow"], {"cases": 16})
                    self.assertEqual(shadow.call_count, 2)
                    self.assertEqual(review.call_count, 2)
                    self.assertEqual(current(install), candidate)
                    self.assertEqual((install / third).read_bytes(), b"third")
                    self.assertFalse(list(install.glob("pending-*")))


@unittest.skipUnless(sys.platform == "linux", "Linux descriptor-based rehearsal")
class PublicShadowInputs(unittest.TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name) / "corpus"
        self.root.mkdir()
        self.expected = {f"public-{i:02}.{role}.json" for i in range(16)
                         for role in ("snapshot", "reference")}
        for name in self.expected:
            (self.root / name).write_bytes(b"{}")

    def test_public_commitment_precedes_mixed_rehearsal(self):
        from rollout_shadow import PUBLIC_SHADOW_LIMITS, inspect

        expected = inspect(self.root, *PUBLIC_SHADOW_LIMITS)
        staged = self.root.parent / "staged"
        with patch("rollout_shadow.PUBLIC_SHADOW_PIN", expected["sha256"]):
            rehearse_activation.stage_public_corpus(self.root, staged)
            self.assertEqual(inspect(staged, *PUBLIC_SHADOW_LIMITS), expected)
            name = "public-00.reference.json"
            (self.root / name).write_bytes(b"[]")
            self.assertEqual((staged / name).read_bytes(), b"{}")
            with self.assertRaisesRegex(ValueError, "unexpected public shadow commitment"):
                rehearse_activation.stage_public_corpus(self.root, self.root.parent / "changed")

    def test_activation_requires_private_network_without_host_fallback(self):
        first = self.root.parent / "first"
        second = self.root.parent / "second"
        first.write_bytes(b"first")
        second.write_bytes(b"second")
        with patch.object(sys, "argv", ["driver", str(first), str(second), "--public-shadow", str(self.root)]), \
                patch.object(os, "getuid", return_value=1000), \
                patch.object(rehearse_activation.platform, "machine", return_value="x86_64"), \
                patch.object(rehearse_activation.platform, "system", return_value="Linux"), \
                patch.object(subprocess, "run", side_effect=subprocess.CalledProcessError(1, "bwrap")) as launch:
            with self.assertRaises(subprocess.CalledProcessError):
                rehearse_activation.main()
        launch.assert_called_once()
        command = launch.call_args.args[0]
        self.assertEqual(command[0], "/usr/bin/bwrap")
        self.assertIn("--unshare-net", command)
        self.assertIn("/public-shadow/public-00.reference.json", command)
        self.assertNotIn("/source/fixtures/oracle/public-00.reference.json", command)
        self.assertNotIn("--share-net", command)
        self.assertEqual(launch.call_args.kwargs["env"], {})
        # The rehearsal imports only the modules mounted under /source.
        # Smoke-test that import graph without running a candidate or Git.
        with TemporaryDirectory() as modules:
            for index, value in enumerate(command):
                if value == "--ro-bind" and command[index + 2].startswith("/source/scripts/"):
                    source = Path(command[index + 1])
                    (Path(modules) / source.name).write_bytes(source.read_bytes())
            imports = ("import sys; sys.path.insert(0, sys.argv[1]); "
                       "import activate, rollout_shadow, release_checks, rehearse_activation, verify_promotion")
            subprocess.run([sys.executable, "-IB", "-c", imports, modules], check=True,
                           env={}, capture_output=True, timeout=15)

    def test_only_expected_descriptor_names_in_stable_order(self):
        with ExitStack() as stack:
            files = public_inputs(self.root, stack)
            self.assertEqual(list(files), sorted(self.expected))
            self.assertEqual(len(set(files.values())), 32)
            for fd in files.values():
                self.assertEqual(os.read(fd, 3), b"{}")

    def test_directory_symlink_rejected(self):
        link = self.root.parent / "alias"
        link.symlink_to(self.root, target_is_directory=True)
        with ExitStack() as stack, self.assertRaises(OSError):
            public_inputs(link, stack)

    def test_extra_or_substituted_names_rejected(self):
        for name in (".hidden", "public-16.reference.json", "public-01.json"):
            with self.subTest(extra=name):
                extra = self.root / name
                extra.touch()
                with ExitStack() as stack, self.assertRaises(ValueError):
                    public_inputs(self.root, stack)
                extra.unlink()
        (self.root / "public-00.reference.json").rename(self.root / "public-0.reference.json")
        with ExitStack() as stack, self.assertRaises(ValueError):
            public_inputs(self.root, stack)

    def test_replacement_does_not_redirect_descriptor_and_cleanup_closes_it(self):
        name = "public-00.snapshot.json"
        with ExitStack() as stack:
            fd = public_inputs(self.root, stack)[name]
            path = self.root / name
            path.unlink()
            path.write_bytes(b"changed")
            self.assertEqual(os.read(fd, 10), b"{}")
        with self.assertRaises(OSError) as error:
            os.fstat(fd)
        self.assertEqual(error.exception.errno, errno.EBADF)

    def test_missing_invalid_or_linked_entries_rejected(self):
        path = self.root / "public-15.snapshot.json"
        other = self.root / "public-01.snapshot.json"
        for kind in ("missing", "empty", "symlink", "hardlink", "fifo", "directory", "oversized"):
            with self.subTest(kind=kind):
                path.unlink(missing_ok=True)
                if kind == "empty":
                    path.touch()
                elif kind == "symlink":
                    path.symlink_to(other)
                elif kind == "hardlink":
                    path.hardlink_to(other)
                elif kind == "fifo":
                    os.mkfifo(path)
                elif kind == "directory":
                    path.mkdir()
                elif kind == "oversized":
                    with path.open("wb") as output:
                        output.truncate((16 << 20) + 1)
                with ExitStack() as stack, self.assertRaises(ValueError):
                    public_inputs(self.root, stack)
                if path.is_dir():
                    path.rmdir()
