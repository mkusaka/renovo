import hashlib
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
        binary = b"\x7fELF\x02\x01\x01" + bytes(11) + machine.to_bytes(2, "little")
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
    def test_no_partial_verification(self, authenticate):
        with self.assertRaises(ValueError):
            candidate.check(self.root, "main")
        authenticate.assert_not_called()
        authenticate.side_effect = [None, subprocess.CalledProcessError(1, "gh")]
        with self.assertRaises(subprocess.CalledProcessError):
            candidate.check(self.root, self.revision)
