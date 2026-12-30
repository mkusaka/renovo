"""Hash-bound, read-only Yarn Classic graph check for the staged public snapshot."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile

from compare import load, require
from public_corpus import read_files
from public_history_npm import MAJORS

PROJECT = "eslint-plugin-with-tsc-error"
EXPECTED = dict(schema=1, direct=14, wildcard_peers=3, records=206, selectors=239, edges=272,
                sha512_fields=178, legacy_sha1_fields=28)


# Exact leaf records and complete lock digests at the pinned npm PR heads.
LEAVES = {
    34: (
        'prettier@^3.1.0:\n  version "3.1.0"\n  resolved "https://registry.yarnpkg.com/prettier/-/prettier-3.1.0.tgz#c6d16474a5f764ea1a4a373c593b779697744d5e"\n  integrity sha512-TQLvXjq5IAibjh8EpBIkNKxO749UEWABoiIZehEPiY4GNpVdhaFKqSTu+QrlU6D2dPAfubRmtJTi4K4YkQ5eXw==',
        "5eb9b6928f00416540fa1a4e2329e052d62780c37cc4180efc5df5c8adadc382",
    ),
    35: (
        'compare-versions@^6.1.0:\n  version "6.1.0"\n  resolved "https://registry.yarnpkg.com/compare-versions/-/compare-versions-6.1.0.tgz#3f2131e3ae93577df111dba133e6db876ffe127a"\n  integrity sha512-LNZQXhqUvqUTotpZ00qLSaify3b4VFD588aRr8MKFw4CMUr98ytzCW5wDH5qx/DEY5kCDXcbcRuCqL0szEf2tg==',
        "a70de703263b498df2f1745a05303ce7750000074a899d1d7f07cd2272918087",
    ),
}


def proposal(files, case):
    number, _, name, current, target, digest = case
    original = f'"{name}": "{current}"'
    require(files["package.json"].count(original) == 1)
    manifest = files["package.json"].replace(original, f'"{name}": "{target}"')
    require(hashlib.sha256(manifest.encode()).hexdigest() == digest)
    entry, expected = LEAVES[number]
    blocks = files["yarn.lock"].split("\n\n")
    index, = [i for i, block in enumerate(blocks) if block.startswith(f"{name}@{current}:\n")]
    blocks[index] = entry
    lock = "\n\n".join(blocks)
    require(hashlib.sha256(lock.encode()).hexdigest() == expected)
    return manifest, lock


def verify(binary, work, manifest, lock, *, accepted):
    data = dict(schema=1, manifest=manifest, lock=lock)
    proc = subprocess.run([binary, "verify-yarn-graph"], timeout=30,
                          input=json.dumps(data).encode(), env={}, cwd=work, capture_output=True)
    if accepted:
        require(proc.returncode == 0 and not proc.stderr and load(proc.stdout) == EXPECTED)
    else:
        require(proc.returncode == 1 and not proc.stdout
                and proc.stderr == b"renovo: invalid or unsupported Yarn Classic graph\n")


def replay(binary, root):
    path = Path(__file__).resolve().parents[1] / "fixtures/public-corpus.json"
    inventory = json.loads(path.read_bytes())[PROJECT]["files"]
    files = read_files(root / PROJECT, {key: inventory[key] for key in ("package.json", "yarn.lock")})
    with tempfile.TemporaryDirectory() as work:
        base, old = files["package.json"], files["yarn.lock"]
        verify(binary, work, base, old, accepted=True)
        cases = [case for case in MAJORS if case[0] in LEAVES]
        require([case[0] for case in cases] == [34, 35])
        for case in cases:
            manifest, lock = proposal(files, case)
            verify(binary, work, manifest, lock, accepted=True)
            verify(binary, work, manifest, old, accepted=False)
            verify(binary, work, base, lock, accepted=False)
        return dict(EXPECTED, proposed_pairs=len(cases), rejected_mixed_pairs=2 * len(cases))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.binary.resolve(strict=True), args.root), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        print("Yarn graph mismatch")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
