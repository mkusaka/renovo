"""Check the Linux preview against the reviewed build without extraction."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import sys
import tarfile
from package import inventory


def require(condition):
    if not condition:
        raise ValueError("candidate rejected")


MACHINES = {"x86_64": 62, "aarch64": 183}


def verify(archive, manifest, binary, forbidden, arch="x86_64"):
    require(0 < len(archive) <= 64 << 20)
    require(manifest == (hashlib.sha256(archive).hexdigest() + "  renovo.tar.gz\n").encode())
    require(binary[:7] == b"\x7fELF\x02\x01\x01" and binary[18:20] == MACHINES[arch].to_bytes(2, "little"))
    require(all(prefix not in binary for prefix in forbidden))
    expected = {
        "renovo": binary,
        "LICENSE": Path("LICENSE").read_bytes(),
        "README.md": Path("README.md").read_bytes(),
        "bom.cdx.json": (json.dumps(inventory(Path("Cargo.lock").read_text()),
                                    indent=2, sort_keys=True) + "\n").encode(),
    }
    with tarfile.open(fileobj=io.BytesIO(archive), mode="r|gz") as tar:
        for member in tar:
            require(member.name in expected)
            data = expected.pop(member.name)
            require(member.isreg() and not member.linkname and not member.pax_headers)
            require(member.size == len(data) and member.uid == member.gid == member.mtime == 0)
            require(member.mode == (0o755 if member.name == "renovo" else 0o644))
            require(tar.extractfile(member).read() == data)
    require(not expected)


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
               args.binary.read_bytes(), [(str(p) + "/").encode() for p in (Path.cwd(), Path.home())], args.arch)
    except (OSError, tarfile.TarError, EOFError, ValueError, KeyError):
        sys.exit("Preview archive failed verification")


if __name__ == "__main__":
    main()
