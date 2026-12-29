"""Populate an empty libFuzzer corpus with the public registry fixtures."""

import json
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]


def main():
    if len(sys.argv) != 2:
        raise SystemExit("Supply one new corpus directory")
    output = Path(sys.argv[1])
    output.mkdir(parents=True, exist_ok=False)
    pages = json.loads((ROOT / "fixtures/registry-matrix.json").read_text(encoding="utf-8"))
    for number, (source, page) in enumerate(sorted(pages.items())):
        body = page if isinstance(page, str) else json.dumps(page, separators=(",", ":"))
        (output / f"seed-{number}").write_bytes(f"{source}\nwidget\n{body}".encode())
    print(f"Wrote {len(pages)} synthetic registry pages")


if __name__ == "__main__":
    main()
