"""Hash-bound, read-only Yarn Classic graph check for the staged public snapshot."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from compare import require
from public_corpus import read_files

PROJECT = "eslint-plugin-with-tsc-error"
EXPECTED = dict(schema=1, direct=14, wildcard_peers=3, records=206, selectors=239, edges=272,
                sha512_fields=178, legacy_sha1_fields=28)


def replay(binary, root):
    path = Path(__file__).resolve().parents[1] / "fixtures/public-corpus.json"
    inventory = json.loads(path.read_bytes())[PROJECT]["files"]
    files = read_files(root / PROJECT, {key: inventory[key] for key in ("package.json", "yarn.lock")})
    data = dict(schema=1, manifest=files["package.json"], lock=files["yarn.lock"])
    with tempfile.TemporaryDirectory() as work:
        proc = subprocess.run([binary, "verify-yarn-graph"], check=True, timeout=30,
                              input=json.dumps(data).encode(), env={}, cwd=work, capture_output=True)
        report = json.loads(proc.stdout)
        require(not proc.stderr and report == EXPECTED)
        return report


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
