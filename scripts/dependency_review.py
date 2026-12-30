"""Compare registry package identities and declared licenses with the reviewed snapshot."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tomllib

SNAPSHOT = Path("fixtures/dependency-licenses.json")
FUZZ_SNAPSHOT = Path("fixtures/fuzz-dependency-licenses.json")
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"


def project(packages, locked, local_names=("renovo",)):
    local = [(p["name"], p["version"]) for p in locked if "source" not in p]
    if sorted(name for name, _ in local) != sorted(local_names):
        raise ValueError("unexpected local packages")
    expected = {(p["name"], p["version"]): p["checksum"] for p in locked if p.get("source") == REGISTRY}
    if len(expected) + len(local) != len(locked):
        raise ValueError("unexpected lockfile source or duplicate")
    result = {}
    for package in packages:
        name, version = package["name"], package["version"]
        if (name, version) in local and package["source"] is None:
            continue
        if package["source"] != REGISTRY or not package["license"]:
            raise ValueError("unexpected registry or missing declaration")
        checksum = expected.pop((name, version))
        result[f"{name}@{version}"] = [checksum, package["license"]]
    if expected or not result:
        raise ValueError("incomplete inventory")
    return result


def inventory(root, names):
    data = subprocess.run(["cargo", "metadata", "--locked", "--format-version", "1",
                           "--manifest-path", str(root / "Cargo.toml")],
                          check=True, capture_output=True, timeout=180)
    packages = json.loads(data.stdout)["packages"]
    if sorted(p["name"] for p in packages if p["source"] is None) != sorted(names):
        raise ValueError("unexpected local metadata")
    return project(packages, tomllib.loads((root / "Cargo.lock").read_text())["package"], names)


def fuzz_delta(product, harness):
    if any(product[key] != harness[key] for key in product.keys() & harness.keys()):
        raise ValueError("conflicting shared dependency")
    return {
        "fuzz_only": {key: harness[key] for key in sorted(harness.keys() - product.keys())},
        "product_only": sorted(product.keys() - harness.keys()),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--print", action="store_true", help="Show proposed snapshot on stdout")
    parser.add_argument("--print-fuzz", action="store_true", help="Show proposed fuzz inventory delta")
    args = parser.parse_args()
    try:
        snapshot = inventory(Path("."), ("renovo",))
        if args.print:
            print(json.dumps(snapshot, indent=2, sort_keys=True))
            return
        fuzz = inventory(Path("fuzz"), ("renovo", "renovo-fuzz"))
        delta = fuzz_delta(snapshot, fuzz)
        if args.print_fuzz:
            print(json.dumps(delta, indent=2, sort_keys=True))
        elif snapshot != json.loads(SNAPSHOT.read_bytes()) or delta != json.loads(FUZZ_SNAPSHOT.read_bytes()):
            parser.exit(1, "Dependency inventory changed. Review the proposed snapshots.\n")
        else:
            print(json.dumps({"registry_components": len(snapshot), "fuzz_registry_components": len(fuzz)}))
    except (ValueError, KeyError, OSError, subprocess.SubprocessError):
        parser.exit(2, "Dependency metadata check failed\\n")


if __name__ == "__main__":
    main()
