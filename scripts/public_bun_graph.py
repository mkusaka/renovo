"""Offline graph comparison on hash-bound Bun text locks. No project execution."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from compare import require
from public_corpus import read_files


def replay(binary, root):
    path = Path(__file__).resolve().parents[1] / "fixtures/public-bun-graphs.json"
    inventory = json.loads(path.read_bytes())
    require(set(inventory) == {"gain", "pi-aim", "pi-lazy-agents"})
    for name, case in inventory.items():
        files = read_files(root / name, case["files"])
        data = dict(schema=1, manifest=files["package.json"], lock=files["bun.lock"])
        with tempfile.TemporaryDirectory() as work:
            proc = subprocess.run([binary, "verify-bun-graph"], check=True, timeout=30,
                                  input=json.dumps(data).encode(), env={}, cwd=work, capture_output=True)
            report = json.loads(proc.stdout)
            require(not proc.stderr and report == case["expected"])
            print(name, json.dumps(report, sort_keys=True))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        replay(args.binary.resolve(strict=True), args.root)
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        print("Bun graph mismatch")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
