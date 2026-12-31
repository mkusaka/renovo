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
    for manager, source, package, endpoint in [
        ("npm", "npm", "widget", "https://registry.example.invalid/widget"),
        ("dockerfile", "docker", "images.example.invalid/team/base",
         "https://images.example.invalid/v2/team/base/tags/list"),
    ]:
        scope = dict(repository="example/sample", workspace=".", manager=manager, datasource=source, package=package)
        for mode in ("public", "bearer"):
            grant = dict(scope=scope, mode=mode, ttl_seconds=30, endpoint=endpoint)
            frame = json.dumps(dict(job=scope, grant=grant), separators=(",", ":"))
            (output / f"route-{source}-{mode}").write_bytes(b"@route\n" + frame.encode())
    (output / "quay-pages").write_bytes((ROOT / "fuzz/seeds/registry/quay-pages").read_bytes())
    print(f"Wrote {len(pages)} synthetic registry pages, four credential-free routes and a complete Quay catalog")


if __name__ == "__main__":
    main()
