"""Replay a flat npm 9 graph and npm 11 synthetic updates without a registry."""
import argparse
import base64
import hashlib
import io
import json
from pathlib import Path
import subprocess
import sys
import tarfile

from compare import load, require
from groups_oracle import verify

MANIFEST = "package.json"
LOCK = "package-lock.json"
FIXTURE = Path(__file__).resolve().parents[1] / "tests/support/npm_graph.json"


def run(binary, args, request):
    result = subprocess.run([binary, *args], input=json.dumps(request).encode(), env={},
                            capture_output=True, timeout=20, check=True)
    require(not result.stderr)
    return load(result.stdout)


def graph(binary, files):
    return run(binary, ["verify-npm-graph"], dict(schema=1, manifest=files[MANIFEST], lock=files[LOCK]))


def pinned(binary, root):
    verify(root)
    source = root / "lib/modules/manager/npm/__fixtures__/npm9"
    files = {}
    for name, expected in (
        (MANIFEST, "09b3fc0b0615fc020c41a09750117c66a5f94e96d19e6ecf7c5e1362d9447f78"),
        (LOCK, "98eb9c81fdf6aeacb9255547ae89a2cc1e64ad2b9ee414b63d7bc2aa5c4d328c"),
    ):
        raw = (source / name).read_bytes()
        require(hashlib.sha256(raw).hexdigest() == expected)
        files[name] = raw.decode()
    require(graph(binary, files) == dict(schema=1, direct=1, edges=6, records=7))


def replay(binary):
    fixture = load(FIXTURE.read_bytes())
    req = fixture["request"]
    old = req["files"]
    new = run(binary, ["verify-npm-update", "weekly", req["revision"]], req)
    require(new == fixture["expected"])
    for side, files in (("old", old), ("new", new)):
        require(graph(binary, files) == dict(schema=1, direct=2, edges=3, records=4))
        nodes = json.loads(files[LOCK])["packages"]
        for pair in req["trusted"]:
            record = pair[side]
            node = nodes["node_modules/" + pair["package"]]
            require(node == record["node"] and record["script_free"])
            raw = base64.b64decode(record["tgz_base64"], validate=True)
            require("sha512-" + base64.b64encode(hashlib.sha512(raw).digest()).decode() == node["integrity"])
            with tarfile.open(fileobj=io.BytesIO(raw), mode="r:gz") as archive:
                item, = archive.getmembers()
                require(item.isfile() and item.name == "package/package.json" and item.size < 1024)
                package = load(archive.extractfile(item).read())
                require(package == dict(name=pair["package"], version=node["version"],
                                        dependencies=node["dependencies"], license=node["license"]))
    for name in ("middle", "foundation"):
        key = "node_modules/" + name
        require(json.loads(old[LOCK])["packages"][key] == json.loads(new[LOCK])["packages"][key])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--root", type=Path, help="prepared pinned Renovate checkout")
    args = parser.parse_args()
    try:
        binary = args.binary.resolve(strict=True)
        replay(binary)
        if args.root:
            pinned(binary, args.root)
        print(json.dumps(dict(npm9_fixture_checked=bool(args.root), npm11_updates=2, unchanged_nodes=2)))
    except (OSError, KeyError, TypeError, ValueError, tarfile.TarError, subprocess.SubprocessError):
        sys.exit("npm graph comparison failed")


if __name__ == "__main__":
    main()
