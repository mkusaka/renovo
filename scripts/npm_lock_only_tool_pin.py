"""Safely extract the fixed official npm 11.21.3 archive, no install/scripts."""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import tarfile

ARCHIVE_SHA512 = "5Cf+jE+XctbhH/zjOOqXC+ity7eec/Tkk4Ql38tf6w+1htp2wYPHmE4c1R1Es3DY227Ac14+SLrlYJwkBicbTg=="
ARCHIVE_SHA256 = "ee5fc68e724c4bdba38db9d96d9c661d4e736e4be7001ae44d2fbbaa52159514"
ARCHIVE_SIZE = 3023371
MEMBERS = 1944
EXPANDED = 12305084


def require(condition):
    if not condition:
        raise ValueError("unexpected fixed npm archive layout")


def extract(archive, destination):
    blob = archive.read_bytes()
    require(len(blob) == ARCHIVE_SIZE
            and hashlib.sha256(blob).hexdigest() == ARCHIVE_SHA256
            and base64.b64encode(hashlib.sha512(blob).digest()).decode() == ARCHIVE_SHA512)
    with tarfile.open(archive, "r:gz") as tar:
        members = tar.getmembers()
        require(len(members) == MEMBERS and sum(m.size for m in members) == EXPANDED)
        records = []
        known = set()
        prefixes = {}
        for m in members:
            parts = m.name.split("/")
            require(m.isfile() and m.type == tarfile.REGTYPE and m.mode in (0o644, 0o755)
                    and 0 <= m.size <= 151278 and 1 < len(parts) <= 32 and parts[0] == "package"
                    and len(m.name) <= 94 and all(p not in ("", ".", "..") and p.isascii()
                        and all(" " <= c <= "~" and c not in "\\:" for c in p)
                        for p in parts))
            relative = "/".join(parts[1:])
            require(relative not in known)
            known.add(relative)
            for index in range(2, len(parts) + 1):
                path = "/".join(parts[1:index])
                file = index == len(parts)
                folded = path.lower()
                if folded in prefixes:
                    previous, previous_file = prefixes[folded]
                    require(previous == path and not previous_file and not file)
                else:
                    prefixes[folded] = path, file
            records.append((relative, m))
        require("bin/npm-cli.js" in known and "package.json" in known)
        destination.mkdir(mode=0o700)
        hashes = []
        for relative, member in sorted(records):
            data = tar.extractfile(member).read(member.size + 1)
            require(len(data) == member.size)
            path = destination / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            with path.open("xb") as handle:
                handle.write(data)
            path.chmod(0o555 if member.mode == 0o755 else 0o444)
            hashes.append((relative, hashlib.sha256(data).hexdigest()))
    require(json.loads((destination / "package.json").read_bytes())["version"] == "11.21.3")
    return {"archive_size": ARCHIVE_SIZE, "archive_sha256": ARCHIVE_SHA256,
            "archive_sha512_sri": "sha512-" + ARCHIVE_SHA512, "regular_members": MEMBERS,
            "expanded_bytes": EXPANDED,
            "file_roster_sha256": hashlib.sha256(json.dumps(hashes, separators=(",", ":")).encode()).hexdigest(),
            "npm_cli_sha256": hashlib.sha256((destination / "bin/npm-cli.js").read_bytes()).hexdigest(),
            "version": "11.21.3", "lifecycle_scripts": 0}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, required=True)
    parser.add_argument("--destination", type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(extract(args.archive.resolve(strict=True), args.destination), sort_keys=True))


if __name__ == "__main__":
    main()
