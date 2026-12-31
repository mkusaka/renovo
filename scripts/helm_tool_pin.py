"""Verify and manually extract the fixed official Helm 3.19.0 Linux x86-64 tool.

No network, package install, Helm command or project execution. The archive
must be supplied separately from the official release URL. Extraction uses a
new private output directory and a complete immutable member allowlist.
"""
import argparse
import hashlib
import io
import json
from pathlib import Path
import tarfile

from compare import require

VERSION = "3.19.0"
SIZE = 18019607
SHA256 = "a7f81ce08007091b86d8bd696eb4d86b8d0f2e1b9f6c714be62f82f96a594496"
EXPANDED = 60226456
FILES = {
    "linux-amd64/README.md": (3699, "f2d6d0f6ebf39cdff9612ff56be4d12d25ffc675a9cfac5b0a3031452417b929", 0o644),
    "linux-amd64/LICENSE": (11373, "881467e52efeb1807406134b0ec04b1c6f52dc9dc49382713ef9ac4e0cae42f8", 0o644),
    "linux-amd64/helm": (60211384, "e4722a77de9df824214aaf19d43687c49f7cbcf3b107905acea002173777d486", 0o755),
}


def extract(archive, output):
    require(archive.is_file() and not archive.is_symlink())
    require(not output.exists() and not output.is_symlink())
    # Read exactly one bounded private copy. Use those same immutable
    # bytes for hashing and extraction, not a second open on the archive.
    with archive.open("rb") as source:
        blob=source.read(SIZE+1)
    require(len(blob)==SIZE and hashlib.sha256(blob).hexdigest()==SHA256)
    output.mkdir(mode=0o700)
    seen=set()
    total=0
    with tarfile.open(fileobj=io.BytesIO(blob),mode="r|gz") as tar:
        for entry in tar:
            name=entry.name
            require(name not in seen and len(seen)<len(FILES)+1)
            seen.add(name)
            if name=="linux-amd64":
                require(entry.isdir() and entry.size==0)
                continue
            require(name in FILES and entry.isreg() and not entry.sparse)
            size,digest,mode=FILES[name]
            require(entry.size==size and entry.mode==mode)
            total+=size
            require(total<=EXPANDED)
            handle=tar.extractfile(entry)
            require(handle is not None)
            # Only the three exact basename destinations exist; no
            # paths, links or modes are taken from untrusted directory names.
            target=output/name.split("/")[1]
            hasher=hashlib.sha256()
            written=0
            with target.open("xb") as out:
                while payload:=handle.read(1024*1024):
                    written+=len(payload)
                    require(written<=size)
                    hasher.update(payload)
                    out.write(payload)
            require(written==size and hasher.hexdigest()==digest)
            target.chmod(0o400)
    require(seen==set(FILES)|{"linux-amd64"} and total==EXPANDED)
    executable=output/"helm"
    with executable.open("rb") as handle:
        header=handle.read(64)
    require(len(header)==64 and header[:6]==b"\x7fELF\x02\x01"
            and int.from_bytes(header[18:20],"little")==62)
    # Mark the verified binary executable only after the entire fixed
    # archive and metadata roster have succeeded. Do not execute it here.
    executable.chmod(0o500)
    return {"version":VERSION,"archive_sha256":SHA256,"archive_bytes":SIZE,
            "members":len(seen),"expanded_bytes":EXPANDED,
            "binary_sha256":FILES["linux-amd64/helm"][1],"runtime_executed":False}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive",type=Path,required=True)
    parser.add_argument("--output",type=Path,required=True)
    args=parser.parse_args()
    print(json.dumps(extract(args.archive,args.output),sort_keys=True))


if __name__=="__main__":
    main()
