"""Build a deterministic preview archive and a CycloneDX lockfile inventory."""
import argparse
import gzip
import hashlib
import io
import json
import os
from tempfile import mkdtemp
from pathlib import Path
import re
import stat
import shutil
import tarfile
import tomllib


def inventory(lock):
    packages = tomllib.loads(lock)["package"]
    app, = [p for p in packages if p["name"] == "renovo" and "source" not in p]
    # Cargo omits versions from unambiguous dependency names. Keep both
    # forms indexed so future lockfiles can carry several releases of a crate.
    index = {}
    refs = set()
    for package in packages:
        name, version = package["name"], package["version"]
        ref = f"pkg:cargo/{name}@{version}"
        if ref in refs:
            raise ValueError("duplicate component")
        refs.add(ref)
        index.setdefault(name, []).append(ref)
        index[f"{name} {version}"] = [ref]
    edges = []
    for package in packages:
        targets = []
        for key in package.get("dependencies", []):
            matches = index.get(key, [])
            if len(matches) != 1 or matches[0] in targets:
                raise ValueError("invalid dependency reference")
            targets.append(matches[0])
        edges.append({"ref": index[f'{package["name"]} {package["version"]}'][0],
                      "dependsOn": sorted(targets)})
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
            "bom-ref": f'pkg:cargo/{dep["name"]}@{dep["version"]}',
            "hashes": [{"alg": "SHA-256", "content": dep["checksum"]}],
        })
    return {"bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1,
            "metadata": {"component": {"type": "application", "name": "renovo",
                                       "version": app["version"],
                                       "bom-ref": f'pkg:cargo/renovo@{app["version"]}'}},
            "dependencies": edges,
            "components": components}


def write_archive(output, binary, size, lock, license_text, readme):
    if not 0 < size <= 64 << 20:
        raise ValueError("invalid executable size")
    bom = json.dumps(inventory(lock), sort_keys=True, indent=2).encode() + b"\n"
    # Explicitly omit the name even if output is backed by a named file.
    with gzip.GzipFile(filename="", fileobj=output, mode="wb", mtime=0) as stream:
        with tarfile.open(fileobj=stream, mode="w") as tar:
            executable = tarfile.TarInfo("renovo")
            executable.size = size
            executable.mode = 0o755
            tar.addfile(executable, binary)
            if binary.read(1):
                raise ValueError("executable grew while packaging")
            for name, data in (("LICENSE", license_text), ("README.md", readme), ("bom.cdx.json", bom)):
                info = tarfile.TarInfo(name)
                info.size = len(data)
                info.mode = 0o644
                tar.addfile(info, io.BytesIO(data))


def assemble(binary, lock, license_text, readme):
    out = io.BytesIO()
    write_archive(out, io.BytesIO(binary), len(binary), lock, license_text, readme)
    return out.getvalue()


def link_previous_archive(prior, manifest, backup):
    files = (prior, manifest)
    present = [os.path.lexists(path) for path in files]
    if not any(present):
        return False
    if not all(present) or not all(stat.S_ISREG(path.lstat().st_mode) for path in files):
        raise ValueError("ambiguous previous package outputs")
    with prior.open("rb") as source, manifest.open("rb") as checksums:
        if not 0 < os.fstat(source.fileno()).st_size <= 64 << 20:
            raise ValueError("invalid previous archive size")
        digest = hashlib.file_digest(source, "sha256").hexdigest()
        if checksums.read(256) != f"{digest}  renovo.tar.gz\n".encode():
            raise ValueError("previous package checksum mismatch")
    os.link(prior, backup, follow_symlinks=False)
    return True


def package(binary, directory):
    directory.mkdir(parents=True, exist_ok=True)
    work = Path(mkdtemp(dir=directory))
    retain_recovery = False
    try:
        archive = work / "renovo.tar.gz"
        sums = work / "SHA256SUMS"
        with binary.open("rb") as source, archive.open("w+b") as output:
            write_archive(output, source, os.fstat(source.fileno()).st_size,
                          Path("Cargo.lock").read_text(), Path("LICENSE").read_bytes(),
                          Path("README.md").read_bytes())
            if output.tell() > 64 << 20:
                raise ValueError("archive exceeds preview limit")
            output.seek(0)
            checksum = hashlib.file_digest(output, "sha256").hexdigest()
        sums.write_text(f"{checksum}  renovo.tar.gz\n")
        backup = work / "previous.tar.gz"
        destination = directory / archive.name
        manifest = directory / sums.name
        had_previous = link_previous_archive(destination, manifest, backup)
        archive.replace(destination)
        try:
            sums.replace(manifest)
        except OSError:
            try:
                if had_previous:
                    backup.replace(destination)
                else:
                    destination.unlink()
            except OSError:
                retain_recovery = True
                raise
            raise
    finally:
        if not retain_recovery:
            shutil.rmtree(work)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    parser.add_argument("--out", type=Path, default=Path("target/dist"))
    args = parser.parse_args()
    package(args.binary, args.out)


if __name__ == "__main__":
    main()
