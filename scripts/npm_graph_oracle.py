"""Replay a flat npm 9 graph and npm 11 synthetic updates without a registry."""
import argparse
import base64
import hashlib
import io
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile

from compare import load, require
from groups_oracle import verify

MANIFEST = "package.json"
LOCK = "package-lock.json"
FIXTURE = Path(__file__).resolve().parents[1] / "tests/support/npm_graph.json"
PEER_PROBE = """
const Arborist = require(process.argv[1]);
const arb = new Arborist({path: process.cwd(), offline:true, ignoreScripts:true});
arb.loadVirtual().then(tree => {
  const edge = tree.inventory.get('node_modules/alpha').edgesOut.get('foundation');
  console.log(JSON.stringify({edge: edge ? [edge.error, edge.to.location] : null}));
});
"""
VERSION_PROBE = """
const semver = require(process.argv[1]);
const labels = JSON.parse(process.argv[2]);
console.log(JSON.stringify({results:labels.map(([v, range]) => semver.satisfies(v, range))}));
"""


def labels():
    for i in range(3):
        for offset in (0, 1):
            parts = ["1", "0", "1"]
            parts[i] = str((1 << 53) - 1 + offset)
            yield ".".join(parts), "*", offset == 0
    for size in (256, 257):
        yield "1.0.1-" + "a" * (size - 6), "^1.0.1-a", size == 256


def version_cases():
    files = load(FIXTURE.read_bytes())["request"]["files"]
    manifest = load(files[MANIFEST].encode())
    lock = load(files[LOCK].encode())
    alpha = lock["packages"]["node_modules/alpha"]
    for label, spec, valid in labels():
        manifest["dependencies"]["alpha"] = spec
        lock["packages"][""]["dependencies"]["alpha"] = spec
        alpha.update(version=label, resolved=f"https://registry.npmjs.org/alpha/-/alpha-{label}.tgz")
        report = dict(schema=1, direct=2, edges=3, records=4) if valid else None
        yield {MANIFEST: json.dumps(manifest), LOCK: json.dumps(lock)}, report


def peer_cases():
    files = load(FIXTURE.read_bytes())["request"]["files"]
    lock = load(files[LOCK].encode())
    records = lock["packages"]
    owner = records["node_modules/alpha"]
    local = "node_modules/alpha/node_modules/foundation"
    # Both copies are independently needed by middle. A simple orphan
    # check cannot catch a misplaced peer in this graph.
    records["node_modules/alpha/node_modules/middle"] = records["node_modules/middle"]
    records[local] = records["node_modules/foundation"]

    def snapshot():
        return {MANIFEST: files[MANIFEST], LOCK: json.dumps(lock)}

    base = dict(schema=1, direct=2, edges=4, records=6, nested=2)
    yield snapshot(), None, base
    owner["peerDependencies"] = {"foundation": "^1"}
    yield snapshot(), ["PEER LOCAL", local], None
    owner["peerDependenciesMeta"] = {"foundation": {"optional": True}}
    yield snapshot(), ["PEER LOCAL", local], None
    del records[local]
    yield snapshot(), [None, "node_modules/foundation"], dict(base, records=5, nested=1, edges=5, peer_edges=1)


def compare_arborist(npm_root):
    node = shutil.which("node")
    require(node)
    root = npm_root.resolve(strict=True)
    modules = root / "node_modules"
    arborist = modules / "@npmcli/arborist"
    semver = modules / "semver"
    for directory, name, version in [(root, "npm", "11.21.3"), (arborist, "@npmcli/arborist", "9.9.4"),
                                     (semver, "semver", "7.8.6")]:
        pkg = load((directory / "package.json").read_bytes())
        require((pkg["name"], pkg["version"]) == (name, version))
    result = subprocess.run(
        [node, "--permission", f"--allow-fs-read={modules}", "-e", VERSION_PROBE, semver,
         json.dumps([(v, spec) for v, spec, _ in labels()])], stdin=subprocess.DEVNULL,
        capture_output=True, timeout=30, check=True, env={})
    require(load(result.stdout) == dict(results=[expected for _, _, expected in labels()]))
    for files, expected_edge, _ in peer_cases():
        with tempfile.TemporaryDirectory() as scratch:
            for name, text in files.items():
                (Path(scratch) / name).write_text(text, encoding="utf-8")
            result = subprocess.run(
                [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={modules}",
                 "-e", PEER_PROBE, arborist], cwd=scratch, stdin=subprocess.DEVNULL,
                capture_output=True, timeout=30, check=True, env={})
            require(load(result.stdout) == dict(edge=expected_edge))


def compare_graphs(binary):
    peers = [(files, report) for files, _, report in peer_cases()]
    for files, expected_graph in [*peers, *version_cases()]:
        if expected_graph is not None:
            require(graph(binary, files) == expected_graph)
        else:
            payload = dict(schema=1, manifest=files[MANIFEST], lock=files[LOCK])
            held = subprocess.run([binary, "verify-npm-graph"], input=json.dumps(payload).encode(),
                                  env={}, capture_output=True, timeout=20)
            require(held.returncode == 1 and not held.stdout
                    and held.stderr == b"renovo: invalid or unsupported npm graph\n")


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
    parser.add_argument("--npm-root", type=Path, help="trusted npm 11.21.3 distribution for offline Arborist")
    args = parser.parse_args()
    try:
        binary = args.binary.resolve(strict=True)
        replay(binary)
        compare_graphs(binary)
        if args.npm_root:
            compare_arborist(args.npm_root)
        if args.root:
            pinned(binary, args.root)
        print(json.dumps(dict(npm9_fixture_checked=bool(args.root), npm11_updates=2, unchanged_nodes=2,
                              peer_cases=4, version_cases=8, arborist_checked=bool(args.npm_root))))
    except (OSError, KeyError, TypeError, ValueError, tarfile.TarError, subprocess.SubprocessError):
        sys.exit("npm graph comparison failed")


if __name__ == "__main__":
    main()
