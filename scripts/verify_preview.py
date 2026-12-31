"""Check the Linux preview against the reviewed build without extraction."""
import argparse
import hashlib
import io
import json
import os
import subprocess
from pathlib import Path
import sys
import tarfile
import zlib
import abi
from package import inventory


def require(condition):
    if not condition:
        raise ValueError("candidate rejected")


MACHINES = {name: code for code, name in abi.MACHINES.items()}


class ArchiveReader:
    """Hash exactly the bytes consumed by the bounded gzip reader."""

    def __init__(self, source):
        self.source = source
        self.remaining = 64 << 20
        self.digest = hashlib.sha256()

    def read(self, count):
        require(0 < count <= 65536)
        chunk = self.source.read(min(count, self.remaining + 1))
        self.remaining -= len(chunk)
        require(self.remaining >= 0)
        self.digest.update(chunk)
        return chunk


def verify(archive, manifest, binary, forbidden, arch="x86_64"):
    require(binary is not None)
    return verify_stream(io.BytesIO(archive), manifest, io.BytesIO(binary), forbidden, arch)


def verify_stream(archive, manifest, binary, forbidden, arch, *, source_documents=None):
    require(binary is not None)
    stream = ArchiveReader(archive)
    checksum = manifest[:64].decode("ascii")
    executable, sbom = _checked_digests(stream, checksum, manifest, arch, binary, tuple(forbidden),
                                       source_documents=source_documents)
    require(stream.digest.hexdigest() == checksum)
    return dict(schema=1, arch=arch, archive_sha256=checksum,
                binary_sha256=executable, sbom_sha256=sbom)


def check_contents(archive, checksum, manifest, arch, binary):
    """Check authenticated content, optionally comparing a local build byte for byte."""
    return _checked_digests(archive, checksum, manifest, arch,
                            None if binary is None else io.BytesIO(binary))[0]


class PreviewStream(io.RawIOBase):
    """Read one metadata-free gzip member without following concatenated members."""

    def __init__(self, archive):
        super().__init__()
        self.archive = archive
        self.position = 0
        self.pending = archive.read(10)
        # GzipFile writes no optional fields, zero mtime and OS unknown.
        # Accept both ordinary and maximum compression defaults.
        require(self.pending in (b"\x1f\x8b\x08" + bytes(6) + b"\xff",
                                 b"\x1f\x8b\x08" + bytes(5) + b"\x02\xff"))
        self.decoder = zlib.decompressobj(16 + zlib.MAX_WBITS)

    def readable(self):
        return True

    def tell(self):
        return self.position

    def readinto(self, buffer):
        if not buffer or self.decoder.eof:
            return 0
        while True:
            chunk = self.pending or self.archive.read(65536)
            require(chunk)
            data = self.decoder.decompress(chunk, min(len(buffer), 65536))
            self.pending = self.decoder.unconsumed_tail
            if self.decoder.eof:
                # zlib checked the member CRC and size. Reject trailing data
                # both inside the last input block and in the source stream.
                require(not self.decoder.unused_data and not self.archive.read(1))
            if data or self.decoder.eof:
                buffer[:len(data)] = data
                self.position += len(data)
                return len(data)


def _checked_digests(archive, checksum, manifest, arch, binary, forbidden=(), *, source_documents=None):
    require(manifest == (checksum + "  renovo.tar.gz\n").encode())
    digest = hashlib.sha256()
    sbom = hashlib.sha256()
    if source_documents is None:
        license_text, readme, lock = (Path("LICENSE").read_bytes(),
                                      Path("README.md").read_bytes(), Path("Cargo.lock").read_text())
    else:
        # Only the explicit local two-revision rehearsal supplies these
        # independently pinned Git blobs. Production candidate verification
        # still reads the reviewed checkout and exposes no alternate input.
        require(type(source_documents) is tuple and len(source_documents) == 3
                and all(type(document) is bytes for document in source_documents))
        license_text, readme, lock_bytes = source_documents
        lock = lock_bytes.decode("utf-8")
    expected = {
        "renovo": binary,
        "LICENSE": license_text,
        "README.md": readme,
        "bom.cdx.json": (json.dumps(inventory(lock),
                                    indent=2, sort_keys=True) + "\n").encode(),
    }
    # Check the executable in chunks. Retain only enough overlap to catch
    # a forbidden prefix spanning consecutive decompression blocks.
    overlap = max((len(prefix) for prefix in forbidden), default=1) - 1
    carry = b""
    for name, data in expected.items():
        if name != "renovo":
            require(all(prefix not in data for prefix in forbidden))
    try:
        with io.BufferedReader(PreviewStream(archive), buffer_size=65536) as gz:
            # The packager emits four ordered, short-name regular files.
            # Compare raw headers before any archive-controlled extension
            # (PAX, long name, sparse metadata) could allocate a buffer.
            for name, data in expected.items():
                raw = gz.read(tarfile.BLOCKSIZE)
                info = tarfile.TarInfo.frombuf(raw, "utf-8", "strict")
                member = tarfile.TarInfo(name)
                member.mode = 0o755 if name == "renovo" else 0o644
                member.size = info.size if name == "renovo" else len(data)
                if name == "renovo":
                    require(20 <= member.size <= 64 << 20)
                require(raw == member.tobuf())
                for offset in range(0, member.size, 65536):
                    size = min(65536, member.size - offset)
                    chunk = gz.read(size)
                    require(len(chunk) == size)
                    if member.name == "renovo":
                        digest.update(chunk)
                    elif member.name == "bom.cdx.json":
                        sbom.update(chunk)
                    if member.name == "renovo" and offset == 0:
                        try:
                            require(abi.machine(chunk[:20]) == arch)
                        except KeyError as error:
                            raise ValueError("unsupported machine") from error
                    if name == "renovo":
                        if data is not None:
                            require(chunk == data.read(size))
                        if forbidden:
                            window = carry + chunk
                            require(all(prefix not in window for prefix in forbidden))
                            carry = window[-overlap:] if overlap else b""
                    else:
                        require(chunk == memoryview(data)[offset:offset + size])
                if name == "renovo" and data is not None:
                    require(not data.read(1))
                padding = -member.size % tarfile.BLOCKSIZE
                require(gz.read(padding) == bytes(padding))
            # Two end blocks, padded to the packager's record boundary.
            # Read one byte past the expected end to verify the gzip
            # trailer and reject hidden payloads after the tar terminator.
            tail = 2 * tarfile.BLOCKSIZE
            tail += -(gz.tell() + tail) % tarfile.RECORDSIZE
            require(gz.read(tail + 1) == bytes(tail))
    except (tarfile.HeaderError, zlib.error, EOFError) as error:
        raise ValueError("invalid compressed archive") from error
    return digest.hexdigest(), sbom.hexdigest()


def build_prefixes():
    # The Rust toolchain and registry can live outside HOME, especially in CI.
    result = subprocess.run(["rustc", "--print", "sysroot"], capture_output=True,
                            check=True, timeout=15)
    root = Path(os.fsdecode(result.stdout.rstrip(b"\r\n")))
    require(root.is_absolute() and root != Path("/"))
    cargo = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).absolute()
    paths = (Path.cwd(), Path.home(), cargo, root)
    return {os.fsencode(prefix) + b"/" for path in paths
            for prefix in (path, path.resolve()) if prefix != Path("/")}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dist", type=Path, default=Path("target/dist"))
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    parser.add_argument("--arch", choices=MACHINES, default="x86_64")
    args = parser.parse_args()
    try:
        archive = args.dist / "renovo.tar.gz"
        with archive.open("rb") as source, (args.dist / "SHA256SUMS").open("rb") as manifest, \
                args.binary.open("rb") as binary:
            result = verify_stream(source, manifest.read(128), binary, build_prefixes(), args.arch)
        print(json.dumps(result, sort_keys=True))
    except (OSError, subprocess.SubprocessError, tarfile.TarError, EOFError, ValueError, KeyError):
        sys.exit("Preview archive failed verification")


if __name__ == "__main__":
    main()
