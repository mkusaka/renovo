from contextlib import chdir, redirect_stderr, redirect_stdout
import gzip
import hashlib
import io
import json
import tarfile
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from package import assemble
from verify_preview import MACHINES, check_contents, main, verify


def compressed(data):
    output = io.BytesIO()
    with gzip.GzipFile(fileobj=output, mode="wb", mtime=0) as gz:
        gz.write(data)
    return output.getvalue()


class Candidate(unittest.TestCase):
    binary = b"\x7fELF\x02\x01\x01" + bytes(9) + b"\x03\x00" + b"\x3e\x00example"

    def run_cli(self, arch, binary, archive, success):
        stdout, stderr = io.StringIO(), io.StringIO()
        with TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "renovo.tar.gz").write_bytes(archive)
            (root / "renovo").write_bytes(binary)
            checksum = hashlib.sha256(archive).hexdigest()
            (root / "SHA256SUMS").write_text(checksum + "  renovo.tar.gz\n")
            argv = ["verify_preview.py", "--arch", arch, "--dist", directory,
                    "--binary", str(root / "renovo")]
            with patch("sys.argv", argv), patch("verify_preview.build_prefixes", return_value=()), \
                    redirect_stdout(stdout), redirect_stderr(stderr):
                if success:
                    main()
                else:
                    with self.assertRaises(SystemExit) as error:
                        main()
                    self.assertEqual(error.exception.code, "Preview archive failed verification")
                    self.assertEqual(stdout.getvalue(), "")
            self.assertEqual(stderr.getvalue(), "")
            self.assertNotIn(directory, stdout.getvalue())
        return stdout.getvalue()

    def test_cli_reports_only_verified_digests_and_architecture(self):
        for arch, machine in MACHINES.items():
            binary = self.binary[:18] + machine.to_bytes(2, "little") + self.binary[20:]
            archive = assemble(binary, Path("Cargo.lock").read_text(),
                               Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
            with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as package:
                sbom = package.extractfile("bom.cdx.json").read()
            result = self.run_cli(arch, binary, archive, True)
            self.assertEqual(json.loads(result), dict(
                schema=1, arch=arch, archive_sha256=hashlib.sha256(archive).hexdigest(),
                binary_sha256=hashlib.sha256(binary).hexdigest(),
                sbom_sha256=hashlib.sha256(sbom).hexdigest()))

    def test_invalid_sbom_emits_no_digest_even_with_matching_archive_checksum(self):
        with patch("package.inventory", return_value={"unexpected": "private diagnostic"}):
            archive = assemble(self.binary, Path("Cargo.lock").read_text(),
                               Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
        self.run_cli("x86_64", self.binary, archive, False)

    def test_same_size_document_substitution_fails_local_and_candidate_checks(self):
        lock = Path("Cargo.lock").read_text()
        documents = {name: Path(name).read_bytes() for name in ("LICENSE", "README.md")}
        valid = assemble(self.binary, lock, documents["LICENSE"], documents["README.md"])
        checksum = hashlib.sha256(valid).hexdigest()
        manifest = (checksum + "  renovo.tar.gz\n").encode()
        self.assertEqual(check_contents(io.BytesIO(valid), checksum, manifest, "x86_64", None),
                         hashlib.sha256(self.binary).hexdigest())

        for name, original in documents.items():
            with self.subTest(member=name):
                modified = dict(documents)
                modified[name] = bytes([original[0] ^ 1]) + original[1:]
                archive = assemble(self.binary, lock, modified["LICENSE"], modified["README.md"])
                self.run_cli("x86_64", self.binary, archive, False)
                checksum = hashlib.sha256(archive).hexdigest()
                manifest = (checksum + "  renovo.tar.gz\n").encode()
                with self.assertRaises(ValueError):
                    check_contents(io.BytesIO(archive), checksum, manifest, "x86_64", None)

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

    def test_elf_kind_checked_even_when_local_build_matches(self):
        for kind in (0, 1, 2, 3, 4):
            binary = self.binary[:16] + kind.to_bytes(2, "little") + self.binary[18:]
            archive = assemble(binary, Path("Cargo.lock").read_text(),
                               Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
            manifest = (hashlib.sha256(archive).hexdigest() + "  renovo.tar.gz\n").encode()
            with self.subTest(kind=kind):
                if kind in (2, 3):
                    verify(archive, manifest, binary, ())
                else:
                    with self.assertRaises(ValueError):
                        verify(archive, manifest, binary, ())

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

    def test_matching_documentation_and_inventory_must_also_clear_prefix_checks(self):
        lock = Path("Cargo.lock").read_bytes()
        marker = b"synthetic-builder/"
        with TemporaryDirectory() as directory, chdir(directory):
            Path("Cargo.lock").write_bytes(lock)
            for member in ("README.md", "LICENSE", "bom.cdx.json"):
                for name in ("README.md", "LICENSE"):
                    Path(name).write_bytes(b"x" * 65532 + marker if member == name else b"text")
                archive = assemble(self.binary, lock.decode(), Path("LICENSE").read_bytes(),
                                   Path("README.md").read_bytes())
                manifest = (hashlib.sha256(archive).hexdigest() + "  renovo.tar.gz\n").encode()
                verify(archive, manifest, self.binary, ())
                prefix = b"pkg:cargo/renovo@" if member == "bom.cdx.json" else marker
                with self.subTest(member=member), self.assertRaises(ValueError):
                    verify(archive, manifest, self.binary, iter([prefix]))

    def test_toolchain_and_registry_outside_home_are_checked(self):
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

    def test_owner_and_link_names_are_empty_even_with_a_matching_checksum(self):
        data = assemble(self.binary, Path("Cargo.lock").read_text(),
                        Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
        for field in ("uname", "gname", "linkname"):
            output = io.BytesIO()
            with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as src, \
                    tarfile.open(fileobj=output, mode="w") as dst:
                for member in src:
                    if member.name == "README.md":
                        setattr(member, field, "synthetic-builder")
                    dst.addfile(member, src.extractfile(member))
            changed = compressed(output.getvalue())
            manifest = (hashlib.sha256(changed).hexdigest() + "  renovo.tar.gz\n").encode()
            with self.subTest(field=field), self.assertRaises(ValueError):
                verify(changed, manifest, self.binary, ())

    def test_preview_stream_limits_reads_and_scans_across_chunk_boundaries(self):
        from verify_preview import verify_stream

        class Bounded(io.BytesIO):
            def read(self, size=-1):
                if not 0 < size <= 65536:
                    raise AssertionError("unbounded preview read")
                return super().read(size)

        marker = b"synthetic-build-prefix/"
        binary = self.binary.ljust(65533, b"x") + marker + bytes(65536)
        data = assemble(binary, Path("Cargo.lock").read_text(),
                        Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
        manifest = (hashlib.sha256(data).hexdigest() + "  renovo.tar.gz\n").encode()
        report = verify_stream(Bounded(data), manifest, Bounded(binary), (), "x86_64")
        self.assertEqual(report["binary_sha256"], hashlib.sha256(binary).hexdigest())
        for local, forbidden, sums in (
            (binary, (marker,), manifest), (binary + b"x", (), manifest),
            (binary[:-1], (), manifest), (binary, (), b"0" * 64 + manifest[64:]),
        ):
            with self.assertRaises(ValueError):
                verify_stream(Bounded(data), sums, Bounded(local), forbidden, "x86_64")

    def test_compressed_limit_is_inclusive(self):
        from verify_preview import ArchiveReader
        stream = ArchiveReader(io.BytesIO(b"1234"))
        stream.remaining = 3
        self.assertEqual(stream.read(3), b"123")
        with self.assertRaises(ValueError):
            stream.read(1)

    def test_partial_final_chunk_must_match_local_build(self):
        binary = self.binary.ljust(131073, b"x")
        data = assemble(binary, Path("Cargo.lock").read_text(),
                        Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
        manifest = (hashlib.sha256(data).hexdigest() + "  renovo.tar.gz\n").encode()
        verify(data, manifest, binary, ())
        with self.assertRaises(ValueError):
            verify(data, manifest, binary[:-1] + b"y", ())
        with self.assertRaises(ValueError):
            verify(data, manifest, None, ())

    def test_single_gzip_member_has_no_builder_metadata_or_ignored_suffix(self):
        archive = assemble(self.binary, Path("Cargo.lock").read_text(),
                           Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
        empty = compressed(b"")
        raw = gzip.decompress(archive)
        for label, changed in [
            ("name", archive[:3] + b"\x08" + archive[4:10] + b"builder\0" + archive[10:]),
            ("comment", archive[:3] + b"\x10" + archive[4:10] + b"builder\0" + archive[10:]),
            ("timestamp", archive[:4] + b"\x01" + archive[5:]),
            ("padding", archive + b"\0"),
            ("empty prefix", empty + archive),
            ("empty suffix", archive + empty),
            ("split", compressed(raw[:512]) + compressed(raw[512:])),
        ]:
            with self.subTest(label=label):
                self.assertEqual(gzip.decompress(changed), raw)
                self.run_cli("x86_64", self.binary, changed, False)

    def test_suffix_after_a_short_read_is_not_lost_to_buffering(self):
        archive = assemble(self.binary, Path("Cargo.lock").read_text(),
                           Path("LICENSE").read_bytes(), Path("README.md").read_bytes())

        class Split(io.BytesIO):
            def read(self, n):
                if self.tell() < len(archive):
                    n = min(n, len(archive) - self.tell())
                return super().read(n)

        altered = archive + b"\0"
        digest = hashlib.sha256(altered).hexdigest()
        manifest = (digest + "  renovo.tar.gz\n").encode()
        with self.assertRaises(ValueError):
            check_contents(Split(altered), digest, manifest, "x86_64", None)

    def test_only_packaged_headers_and_exact_terminator_are_accepted(self):
        archive = assemble(self.binary, Path("Cargo.lock").read_text(),
                           Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
        raw = gzip.decompress(archive)
        edited = bytearray(raw)
        edited[tarfile.BLOCKSIZE + len(self.binary)] = 1
        extension = tarfile.TarInfo("pax")
        extension.type = tarfile.XHDTYPE
        extension.size = 1 << 30
        bad_crc = archive[:-8] + bytes([archive[-8] ^ 1]) + archive[-7:]
        for altered in [compressed(edited), compressed(raw[:-1]), archive[:-4], bad_crc,
                        archive + compressed(b"extra"), compressed(raw + bytes(10240)),
                        compressed(extension.tobuf() + raw)]:
            manifest = (hashlib.sha256(altered).hexdigest() + "  renovo.tar.gz\n").encode()
            with self.assertRaises(ValueError):
                verify(altered, manifest, self.binary, ())
