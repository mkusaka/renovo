"""Compare registry package identities and declared licenses with the reviewed snapshot."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tomllib

SNAPSHOT = Path("fixtures/dependency-licenses.json")
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"


def project(packages, locked):
    expected = {(p["name"], p["version"]): p["checksum"] for p in locked if p.get("source") == REGISTRY}
    if len(expected) + 1 != len(locked):
        raise ValueError("unexpected lockfile source or duplicate")
    result = {}
    for package in packages:
        name, version = package["name"], package["version"]
        if name == "renovo" and package["source"] is None:
            continue
        if package["source"] != REGISTRY or not package["license"]:
            raise ValueError("unexpected registry or missing declaration")
        checksum = expected.pop((name, version))
        result[f"{name}@{version}"] = [checksum, package["license"]]
    if expected or not result:
        raise ValueError("incomplete inventory")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--print", action="store_true", help="Show proposed snapshot on stdout")
    args = parser.parse_args()
    try:
        data = subprocess.run(["cargo", "metadata", "--locked", "--format-version", "1"],
                              check=True, capture_output=True, timeout=180)
        snapshot = project(json.loads(data.stdout)["packages"],
                           tomllib.loads(Path("Cargo.lock").read_text())["package"])
        if args.print:
            print(json.dumps(snapshot, indent=2, sort_keys=True))
        elif snapshot != json.loads(SNAPSHOT.read_bytes()):
            parser.exit(1, "Dependency inventory changed. Review the proposed snapshot.\\n")
        else:
            print(json.dumps({"registry_components": len(snapshot)}))
    except (ValueError, KeyError, OSError, subprocess.SubprocessError):
        parser.exit(2, "Dependency metadata check failed\\n")


if __name__ == "__main__":
    main()
