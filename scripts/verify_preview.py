"""Check the Linux preview against the reviewed build without extraction."""
import gzip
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
from package import inventory


def require(condition):
    if not condition:
        raise ValueError("candidate rejected")


MACHINES = {"x86_64": 62, "aarch64": 183}


def verify(archive, manifest, binary, forbidden, arch="x86_64"):
    require(binary is not None and all(prefix not in binary for prefix in forbidden))
    require(0 < len(archive) <= 64 << 20)
    check_contents(io.BytesIO(archive), hashlib.sha256(archive).hexdigest(), manifest, arch, binary)


def check_contents(archive, checksum, manifest, arch, binary):
    """Check authenticated content, optionally comparing a local build byte for byte."""
    require(manifest == (checksum + "  renovo.tar.gz\n").encode())
    digest = hashlib.sha256()
    expected = {
        "renovo": binary,
        "LICENSE": Path("LICENSE").read_bytes(),
        "README.md": Path("README.md").read_bytes(),
        "bom.cdx.json": (json.dumps(inventory(Path("Cargo.lock").read_text()),
                                    indent=2, sort_keys=True) + "\n").encode(),
    }
    try:
        with gzip.GzipFile(fileobj=archive, mode="rb") as gz, \
                tarfile.open(fileobj=gz, mode="r|") as tar:
            for index, member in enumerate(tar):
                if index == 0 and binary is None:
                    require(member.name == "renovo")
                require(member.name in expected)
                data = expected.pop(member.name)
                require(member.type == tarfile.REGTYPE and not member.linkname and not member.pax_headers)
                require(not member.uname and not member.gname)
                require(member.uid == member.gid == member.mtime == 0)
                if data is not None:
                    require(member.size == len(data))
                if member.name == "renovo":
                    require(20 <= member.size <= 64 << 20)
                require(member.mode == (0o755 if member.name == "renovo" else 0o644))
                with tar.extractfile(member) as stream:
                    for offset in range(0, member.size, 65536):
                        size = min(65536, member.size - offset)
                        chunk = stream.read(size)
                        require(len(chunk) == size)
                        if member.name == "renovo":
                            digest.update(chunk)
                        if member.name == "renovo" and offset == 0:
                            require(chunk[:7] == b"\x7fELF\x02\x01\x01")
                            require(chunk[18:20] == MACHINES[arch].to_bytes(2, "little"))
                        if data is not None:
                            require(chunk == memoryview(data)[offset:offset + size])
    except zlib.error as error:
        raise ValueError("invalid compressed archive") from error
    require(not expected)
    return digest.hexdigest()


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
        require(archive.stat().st_size <= 64 << 20)
        verify(archive.read_bytes(), (args.dist / "SHA256SUMS").read_bytes(),
               args.binary.read_bytes(), build_prefixes(), args.arch)
    except (OSError, subprocess.SubprocessError, tarfile.TarError, EOFError, ValueError, KeyError):
        sys.exit("Preview archive failed verification")


if __name__ == "__main__":
    main()
