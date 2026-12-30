import hashlib
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from package import assemble
import verify_candidates as candidate


class Pair(unittest.TestCase):
    revision = "a" * 40

    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        for arch, machine in candidate.MACHINES.items():
            self.create(arch, machine)

    def create(self, arch, machine):
        directory = self.root / ("renovo-linux-" + arch)
        directory.mkdir(exist_ok=True)
        binary = b"\x7fELF\x02\x01\x01" + bytes(9) + b"\x03\x00" + machine.to_bytes(2, "little")
        data = assemble(binary, Path("Cargo.lock").read_text(),
                        Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
        (directory / "renovo.tar.gz").write_bytes(data)
        (directory / "SHA256SUMS").write_text(hashlib.sha256(data).hexdigest() + "  renovo.tar.gz\n")

    @patch("verify_candidates.subprocess.run")
    def test_pair_checks_each_claim_and_machine(self, run):
        report = candidate.check(self.root, self.revision)
        self.assertEqual(set(report["sha256"]), set(candidate.MACHINES))
        self.assertEqual(run.call_count, 2)
        for call in run.call_args_list:
            args = call.args[0]
            self.assertEqual(args[args.index("--source-digest") + 1], self.revision)
            self.assertIn("--deny-self-hosted-runners", args)
            self.assertIn("refs/heads/main", args)
            self.assertIn("mkusaka/renovo/.github/workflows/candidate.yml", args)
            self.assertTrue(call.kwargs["check"])
        self.create("aarch64", 62)
        with self.assertRaises(ValueError):
            candidate.check(self.root, self.revision)

    @patch("verify_candidates.authenticate")
    def test_trailing_data_rejected_after_both_attestations(self, authenticate):
        directory = self.root / "renovo-linux-aarch64"
        path = directory / "renovo.tar.gz"
        changed = path.read_bytes() + b"\0"
        path.write_bytes(changed)
        (directory / "SHA256SUMS").write_text(hashlib.sha256(changed).hexdigest() + "  renovo.tar.gz\n")
        with self.assertRaises(ValueError):
            candidate.check(self.root, self.revision)
        self.assertEqual(authenticate.call_count, 2)

    @patch("verify_candidates.subprocess.run")
    def test_full_sha256_revision_is_forwarded_to_both_checks(self, run):
        for revision in ["0"*40, "0"*64, "a"*63, "f"*65, "B"*64, "1"*41]:
            with self.assertRaises(ValueError):
                candidate.check(self.root, revision)
        run.assert_not_called()
        revision = "bc"*32
        report = candidate.check(self.root, revision)
        self.assertEqual(report["revision"], revision)
        self.assertEqual(run.call_count, 2)
        for call in run.call_args_list:
            args = call.args[0]
            self.assertEqual(args[args.index("--source-digest") + 1], revision)

    def test_private_copies_are_scoped_to_verified_pair(self):
        with patch("verify_candidates.authenticate"):
            with candidate.check_pair(self.root, self.revision) as (report, binaries, copies):
                self.assertEqual(set(binaries), set(candidate.MACHINES))
                self.assertEqual(len(set(copies.values())), 2)
                for arch, path in copies.items():
                    source = self.root / ("renovo-linux-" + arch) / path.name
                    source.write_bytes(b"replaced")
                    self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(),
                                     report["sha256"][arch])
            self.assertFalse(any(path.exists() for path in copies.values()))

    @patch("verify_candidates.authenticate")
    def test_both_inputs_are_frozen_before_first_authentication(self, authenticate):
        other = self.root / "renovo-linux-aarch64"

        def replace(*_):
            if authenticate.call_count == 1:
                (other / "SHA256SUMS").unlink()
                (other / "renovo.tar.gz").unlink()

        authenticate.side_effect = replace
        report = candidate.check(self.root, self.revision)
        self.assertEqual(set(report["sha256"]), set(candidate.MACHINES))
        self.assertEqual(authenticate.call_count, 2)

    @patch("verify_candidates.authenticate")
    def test_invalid_second_input_never_starts_authentication(self, authenticate):
        link = self.root / "indirect"
        link.symlink_to(self.root, target_is_directory=True)
        with self.assertRaises(OSError):
            candidate.check(link, self.revision)
        other = self.root / "renovo-linux-aarch64"
        for name in ("SHA256SUMS", "renovo.tar.gz"):
            item = other / name
            saved = other / "original"
            item.rename(saved)
            item.symlink_to(saved)
            with self.assertRaises(OSError):
                candidate.check(self.root, self.revision)
            item.unlink()
            os.mkfifo(item)
            with self.assertRaises(ValueError):
                candidate.check(self.root, self.revision)
            item.unlink()
            saved.rename(item)
        authenticate.assert_not_called()

    def test_directory_in_place_of_archive_does_not_leak_a_descriptor(self):
        with candidate.input_directory(self.root) as base:
            name = "renovo-linux-x86_64"
            fd = os.open(name, os.O_RDONLY | os.O_DIRECTORY, dir_fd=base)
            with patch("verify_candidates.os.open", return_value=fd), self.assertRaises(ValueError):
                with candidate.member(base, name, 64 << 20):
                    self.fail("directory accepted as a regular file")
            with self.assertRaises(OSError):
                os.fstat(fd)

    @patch("verify_candidates.authenticate")
    def test_no_partial_verification(self, authenticate):
        with self.assertRaises(ValueError):
            candidate.check(self.root, "main")
        authenticate.assert_not_called()
        authenticate.side_effect = [None, subprocess.CalledProcessError(1, "gh")]
        with patch("verify_candidates.check_contents") as inspect:
            with self.assertRaises(subprocess.CalledProcessError):
                candidate.check(self.root, self.revision)
            inspect.assert_not_called()

    @patch("verify_candidates.authenticate")
    def test_first_private_archive_must_survive_second_verification(self, authenticate):
        copies = []

        def change(archive, revision):
            copies.append(archive)
            if len(copies) == 2:
                copies[0].write_bytes(b"changed")

        authenticate.side_effect = change
        with self.assertRaises(ValueError):
            candidate.check(self.root, self.revision)
        self.assertEqual(len(copies), 2)
        self.assertFalse(any(path.exists() for path in copies))

    @patch("verify_candidates.authenticate")
    def test_clean_checkout_required_before_authentication(self, authenticate):
        import contextlib
        import io
        import json
        import os
        import sys

        checkout = self.root / "source"
        checkout.mkdir()
        for name in ["Cargo.lock", "LICENSE", "README.md"]:
            (checkout / name).write_bytes(Path(name).read_bytes())
        env = {"PATH": os.environ["PATH"], "HOME": str(self.root), "GIT_CONFIG_NOSYSTEM": "1",
               "GIT_CONFIG_GLOBAL": os.devnull, "GIT_TERMINAL_PROMPT": "0"}
        with contextlib.chdir(checkout), patch.dict(os.environ, env, clear=True):
            def git(*args):
                return subprocess.run(["git", *args], capture_output=True, timeout=15,
                                      check=True).stdout.decode().strip()

            git("init", "--template=", "-q", "-b", "main")
            git("add", ".")
            git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                "commit", "-qm", "Stage reviewed release metadata")
            head = git("rev-parse", "HEAD")

            def verify(revision, ok, calls=0):
                authenticate.reset_mock()
                out, err = io.StringIO(), io.StringIO()
                with patch.object(sys, "argv", ["verify", str(self.root), revision]), \
                        contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                    if ok:
                        candidate.main()
                    else:
                        with self.assertRaises(SystemExit) as stopped:
                            candidate.main()
                        self.assertEqual(stopped.exception.code, 1)
                if ok:
                    self.assertEqual(authenticate.call_count, 2)
                    self.assertEqual(json.loads(out.getvalue())["revision"], head)
                    self.assertEqual(err.getvalue(), "")
                else:
                    self.assertEqual(authenticate.call_count, calls)
                    self.assertEqual(out.getvalue(), "")
                    self.assertEqual(err.getvalue(), "Signed candidate verification failed\n")

            verify(head, True)
            # Both signatures can succeed while the checkout drifts.
            def drift(*args):
                Path("private-marker").write_text("sensitive fixture")

            authenticate.side_effect = drift
            verify(head, False, calls=2)
            authenticate.side_effect = None
            Path("private-marker").unlink()
            verify("0" * 40, False)
            Path("private-marker").write_text("sensitive fixture")
            verify(head, False)
            Path("private-marker").unlink()
            Path("LICENSE").write_text("modified")
            verify(head, False)
            git("add", "LICENSE")
            verify(head, False)
