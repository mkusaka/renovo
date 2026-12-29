import hashlib
from pathlib import Path
import unittest
from package import assemble
from verify_preview import verify


class Candidate(unittest.TestCase):
    binary = b"\x7fELF\x02\x01\x01" + bytes(11) + b"\x3e\x00example"

    def check(self, binary, readme, forbidden=(), extra=b""):
        archive = assemble(binary, Path("Cargo.lock").read_text(),
                           Path("LICENSE").read_bytes(), readme)
        manifest = (hashlib.sha256(archive).hexdigest() + "  renovo.tar.gz\n").encode()
        verify(archive, manifest + extra, self.binary, forbidden)

    def test_target_machine_is_checked_independently(self):
        binary = self.binary[:18] + bytes([183, 0]) + self.binary[20:]
        archive = assemble(binary, Path("Cargo.lock").read_text(),
                           Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
        manifest = (hashlib.sha256(archive).hexdigest() + "  renovo.tar.gz\n").encode()
        verify(archive, manifest, binary, (), "aarch64")
        with self.assertRaises(ValueError):
            verify(archive, manifest, binary, (), "x86_64")

    def test_artifact_contract(self):
        readme = Path("README.md").read_bytes()
        self.check(self.binary, readme)
        for binary, doc, forbidden, extra in [
                (self.binary + b"changed", readme, (), b""),
                (self.binary, b"wrong", (), b""),
                (self.binary, readme, (b"example",), b""),
                (self.binary, readme, (), b"unexpected entry")]:
            with self.assertRaises(ValueError):
                self.check(binary, doc, forbidden, extra)

    def test_toolchain_and_registry_outside_home_are_checked(self):
        from unittest.mock import patch
        from verify_preview import build_prefixes
        with patch("verify_preview.subprocess.run") as run, patch.dict(
                "os.environ", {"CARGO_HOME": "/synthetic/registry"}):
            run.return_value.stdout = b"/synthetic/toolchain\n"
            prefixes = build_prefixes()
            self.assertIn(b"/synthetic/toolchain/", prefixes)
            self.assertIn(b"/synthetic/registry/", prefixes)
            for invalid in [b"", b"relative", b"/"]:
                run.return_value.stdout = invalid
                with self.assertRaises(ValueError):
                    build_prefixes()
