"""Build a deterministic preview archive and a CycloneDX lockfile inventory."""
import argparse
import gzip
import hashlib
import io
import json
from pathlib import Path
import re
import tarfile
import tomllib


def inventory(lock):
    packages = tomllib.loads(lock)["package"]
    app, = [p for p in packages if p["name"] == "renovo" and "source" not in p]
    components = []
    for dep in packages:
        if dep is app:
            continue
        if dep.get("source") != "registry+https://github.com/rust-lang/crates.io-index":
            raise ValueError("unexpected package origin")
        if not re.fullmatch("[0-9a-f]{64}", dep["checksum"]):
            raise ValueError("invalid checksum")
        components.append({
            "type": "library", "name": dep["name"], "version": dep["version"],
            "purl": f'pkg:cargo/{dep["name"]}@{dep["version"]}',
            "hashes": [{"alg": "SHA-256", "content": dep["checksum"]}],
        })
    return {"bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1,
            "metadata": {"component": {"type": "application", "name": "renovo",
                                       "version": app["version"]}},
            "components": components}


def assemble(binary, lock, license_text, readme):
    bom = json.dumps(inventory(lock), sort_keys=True, indent=2).encode() + b"\n"
    entries = {"renovo": binary, "LICENSE": license_text, "README.md": readme,
               "bom.cdx.json": bom}
    out = io.BytesIO()
    with gzip.GzipFile(fileobj=out, mode="wb", mtime=0) as stream:
        with tarfile.open(fileobj=stream, mode="w") as tar:
            for name, data in entries.items():
                info = tarfile.TarInfo(name)
                info.size = len(data)
                info.mode = 0o755 if name == "renovo" else 0o644
                tar.addfile(info, io.BytesIO(data))
    return out.getvalue()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    parser.add_argument("--out", type=Path, default=Path("target/dist"))
    args = parser.parse_args()
    archive = assemble(args.binary.read_bytes(), Path("Cargo.lock").read_text(),
                       Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
    args.out.mkdir(parents=True, exist_ok=True)
    dest = args.out / "renovo.tar.gz"
    dest.write_bytes(archive)
    (args.out / "SHA256SUMS").write_text(f"{hashlib.sha256(archive).hexdigest()}  {dest.name}\n")


if __name__ == "__main__":
    main()
