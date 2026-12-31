"""Build a deterministic preview archive and a CycloneDX lockfile inventory."""
import argparse
from contextlib import contextmanager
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
import sys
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


@contextmanager
def private_directory(path, *, parent=None):
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=parent)
    try:
        info = os.fstat(fd)
        if info.st_uid != os.geteuid() or info.st_mode & 0o022:
            raise ValueError("recovery directory is not privately writable")
        yield fd
    finally:
        os.close(fd)


@contextmanager
def recovery_file(directory, name, limit):
    before = os.stat(name, dir_fd=directory, follow_symlinks=False)
    if not stat.S_ISREG(before.st_mode):
        raise ValueError("invalid recovery file")
    fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=directory)
    with os.fdopen(fd, "rb") as source:
        info = os.fstat(source.fileno())
        if (not os.path.samestat(info, before) or info.st_uid != os.geteuid()
                or info.st_mode & 0o022 or not 0 < info.st_size <= limit):
            raise ValueError("invalid recovery file")
        yield source, info.st_size


def recovery_digest(directory, name, *, sync=False):
    with recovery_file(directory, name, 64 << 20) as (source, remaining):
        digest = hashlib.sha256()
        while remaining:
            data = source.read(min(65536, remaining))
            if not data:
                raise ValueError("recovery archive shrank")
            digest.update(data)
            remaining -= len(data)
        if source.read(1):
            raise ValueError("recovery archive grew")
        if sync:
            os.fsync(source.fileno())
        return digest.hexdigest()


def check_recovery_manifest(directory, approved, *, sync=False):
    with recovery_file(directory, "SHA256SUMS", 128) as (source, _):
        if source.read(129) != f"{approved}  renovo.tar.gz\n".encode():
            raise ValueError("recovery manifest does not match approved digest")
        if sync:
            os.fsync(source.fileno())


def recover_previous(directory, staging, approved):
    """Restore exactly one approved local archive; never guess a previous pair."""
    if sys.platform != "linux":
        raise ValueError("preview recovery requires Linux")
    if not re.fullmatch(r"[a-f0-9]{64}", approved):
        raise ValueError("invalid approved archive digest")
    if not re.fullmatch(r"tmp[a-zA-Z0-9_-]{1,61}", staging):
        raise ValueError("invalid staging directory name")
    # As with packaging, the operator owns a trusted output directory and
    # has stopped concurrent readers and writers. No directory scan or
    # implicit backup selection is performed.
    with private_directory(directory) as destination:
        check_recovery_manifest(destination, approved, sync=True)
        try:
            previous = recovery_digest(destination, "renovo.tar.gz", sync=True)
        except FileNotFoundError:
            previous = None
        if previous != approved:
            with private_directory(staging, parent=destination) as source:
                if recovery_digest(source, "previous.tar.gz", sync=True) != approved:
                    raise ValueError("recovery archive does not match approved digest")
                os.replace("previous.tar.gz", "renovo.tar.gz",
                           src_dir_fd=source, dst_dir_fd=destination)
                os.fsync(source)
        else:
            # A prior recovery may have lost its acknowledgement after
            # replacing the archive but before syncing staging.
            try:
                with private_directory(staging, parent=destination) as source:
                    os.fsync(source)
            except FileNotFoundError:
                pass
        os.fsync(destination)
        check_recovery_manifest(destination, approved)
        if recovery_digest(destination, "renovo.tar.gz") != approved:
            raise ValueError("recovery did not restore approved archive")
        return previous != approved


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    operation = parser.add_mutually_exclusive_group()
    operation.add_argument("--binary", type=Path)
    operation.add_argument("--recover-previous", metavar="STAGING_DIR",
                           help="restore previous.tar.gz from one named staging directory")
    parser.add_argument("--approved-previous", metavar="SHA256",
                        help="independently established digest of the previous archive")
    parser.add_argument("--out", type=Path, default=Path("target/dist"))
    args = parser.parse_args()
    if args.recover_previous is None:
        if args.approved_previous is not None:
            parser.error("--approved-previous requires --recover-previous")
        package(args.binary or Path("target/release/renovo"), args.out)
    else:
        if args.approved_previous is None:
            parser.error("--recover-previous requires --approved-previous")
        try:
            restored = recover_previous(args.out, args.recover_previous, args.approved_previous)
        except (OSError, ValueError):
            parser.exit(1, "Preview recovery unconfirmed. Inspect the output pair before retrying.\n")
        print(json.dumps({"schema": 1, "restored": restored, "archive_sha256": args.approved_previous},
                         sort_keys=True))


if __name__ == "__main__":
    main()
