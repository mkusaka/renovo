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
OPTIONAL_PROBE = """
const Arborist = require(process.argv[1]);
const pkg = JSON.parse(require('node:fs').readFileSync('package.json','utf8'));
const [name] = Object.keys(pkg.optionalDependencies);
const arb = new Arborist({path:process.cwd(), offline:true, ignoreScripts:true});
arb.loadVirtual().then(tree => {
  const edge = tree.edgesOut.get(name);
  const row = e => [e.name, e.type, e.error, e.to?.location ?? null];
  const child = edge.to?.edgesOut.get('child');
  console.log(JSON.stringify({edge:[row(edge), ...(child ? [row(child)] : [])]}));
});
"""


DEV_OPTIONAL_PROBE = """
const Arborist = require(process.argv[1]);
const recalculate = require(process.argv[1] + '/lib/calc-dep-flags.js');
const arb = new Arborist({path:process.cwd(), offline:true, ignoreScripts:true});
arb.loadVirtual().then(tree => {
  for (const node of tree.inventory.values()) node.resetDepFlags();
  recalculate(tree);
  const mixed = [...tree.inventory.values()].filter(n => n.devOptional).map(n => n.location);
  console.log(JSON.stringify({edge:mixed.sort()}));
});
"""


def mixed_cases():
    files = load(FIXTURE.read_bytes())["request"]["files"]
    base = dict(schema=1, direct=2, records=4, edges=3)
    mixed = dict(base, dev_optional=2)
    both = ["node_modules/foundation", "node_modules/middle"]
    for kind, expected, report in [
        ("transitive", both, mixed),
        ("root", both, dict(mixed, direct=3, edges=2)),
        ("cycle", both, dict(mixed, edges=4)),
        ("dev_only", [], dict(base, edges=2)),
        ("optional_only", [], dict(base, edges=2)),
        ("missing_marker", both, None),
        ("production", [both[1]], None),
        ("double_requirement", [], None),
    ]:
        manifest = load(files[MANIFEST].encode())
        lock = load(files[LOCK].encode())
        records = lock["packages"]
        prod, dev = records["node_modules/alpha"], records["node_modules/widget"]
        declarations = prod.pop("dependencies")
        if kind == "root":
            manifest["optionalDependencies"] = records[""]["optionalDependencies"] = declarations
        elif kind != "dev_only":
            prod["optionalDependencies"] = declarations
        if kind == "cycle":
            records[both[0]]["dependencies"] = {"middle": "1"}
        elif kind == "optional_only":
            del dev["dependencies"]
        elif kind == "double_requirement":
            dev["optionalDependencies"] = dev.pop("dependencies")
        elif kind == "production":
            prod["dependencies"] = {"foundation": "1"}
        marker = {"dev_only": "dev", "optional_only": "optional"}.get(kind, "devOptional")
        for path in both:
            records[path][marker] = True
        if kind == "missing_marker":
            del records[both[0]][marker]
        yield {MANIFEST: json.dumps(manifest), LOCK: json.dumps(lock)}, expected, report


ROOT_PEER_PROBE = """
const Arborist = require(process.argv[1]);
const pkg = JSON.parse(require('node:fs').readFileSync('package.json','utf8'));
const [name] = Object.keys(pkg.peerDependencies);
const arb = new Arborist({path:process.cwd(), offline:true, ignoreScripts:true});
arb.loadVirtual().then(tree => {
  const edge = tree.edgesOut.get(name);
  console.log(JSON.stringify({edge:[edge.type, edge.error, edge.to?.location ?? null]}));
});
"""


def root_peer_cases():
    files = load(FIXTURE.read_bytes())["request"]["files"]
    base = dict(schema=1, direct=2, records=4, edges=3)
    for kind, name, optional, expected in [
        ("shared", "middle", False, dict(base, direct=3, peer_edges=1)),
        ("shared_optional", "middle", True, dict(base, direct=3, peer_edges=1)),
        ("only", "addon", True, dict(base, direct=0, records=0, edges=0, absent_optional=1)),
        ("absent", "addon", True, dict(base, absent_optional=1)),
        ("present", "addon", False, dict(base, direct=3, records=5, peer_edges=1)),
        ("missing", "addon", False, None),
        ("incompatible", "middle", True, None),
        ("dependency_overlap", "alpha", False, None),
        ("dev_overlap", "widget", False, None),
    ]:
        manifest = load(files[MANIFEST].encode())
        lock = load(files[LOCK].encode())
        if kind == "only":
            for section in ("dependencies", "devDependencies"):
                del manifest[section], lock["packages"][""][section]
            lock["packages"] = {"": lock["packages"][""]}
        records = lock["packages"]
        if kind == "present":
            records["node_modules/addon"] = dict(records["node_modules/foundation"], peer=True,
                resolved="https://registry.npmjs.org/addon/-/addon-1.0.0.tgz")
        for root in manifest, records[""]:
            root["peerDependencies"] = {name: "^2" if kind == "incompatible" else "^1"}
            if optional:
                root["peerDependenciesMeta"] = {name: {"optional": True}}
        location = None if kind in ("missing", "only", "absent") else "node_modules/" + name
        role = {"dependency_overlap": "prod", "dev_overlap": "dev"}.get(
            kind, "peerOptional" if optional else "peer")
        error = {"missing": "MISSING", "incompatible": "INVALID"}.get(kind)
        yield {MANIFEST: json.dumps(manifest), LOCK: json.dumps(lock)}, [role, error, location], expected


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


def optional_cases():
    """The two overlaps have npm precedence rules that Renovo deliberately holds."""
    files = load(FIXTURE.read_bytes())["request"]["files"]
    base = dict(schema=1, direct=2, edges=3, records=4)
    for kind, name, spec, expected in [
        ("absent", "addon", "^1", dict(base, absent_optional=1)),
        ("only", "addon", "^1", dict(schema=1, direct=0, edges=0, records=0, absent_optional=1)),
        ("present", "addon", "^1", dict(base, direct=3, records=5)),
        ("incompatible", "addon", "^2", None),
        ("optional_child", "addon", "^1", dict(base, direct=3, records=5, absent_optional=1)),
        ("required_child", "addon", "^1", None),
        ("shared", "middle", "^1", dict(base, direct=3)),
        ("dependency_overlap", "alpha", "^1", None),
        ("dev_overlap", "widget", "^1", None),
    ]:
        manifest = load(files[MANIFEST].encode())
        lock = load(files[LOCK].encode())
        records = lock["packages"]
        if kind == "only":
            for section in ("dependencies", "devDependencies"):
                del manifest[section], records[""][section]
            lock["packages"] = {"": records[""]}
        manifest["optionalDependencies"] = records[""]["optionalDependencies"] = {name: spec}
        location = None if kind in ("absent", "only") else "node_modules/" + name
        edges = [[name, "dev" if kind == "dev_overlap" else "optional",
                  "INVALID" if kind == "incompatible" else None, location]]
        if name == "addon" and location:
            addon = dict(records["node_modules/foundation"], optional=True,
                         resolved="https://registry.npmjs.org/addon/-/addon-1.0.0.tgz")
            if kind in ("optional_child", "required_child"):
                optional = kind == "optional_child"
                addon["optionalDependencies" if optional else "dependencies"] = {"child": "^1"}
                edges.append(["child", "optional" if optional else "prod", None if optional else "MISSING", None])
            records[location] = addon
        yield {MANIFEST: json.dumps(manifest), LOCK: json.dumps(lock)}, edges, expected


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
    for probe, cases in [(PEER_PROBE, peer_cases()), (OPTIONAL_PROBE, optional_cases()),
                         (ROOT_PEER_PROBE, root_peer_cases()), (DEV_OPTIONAL_PROBE, mixed_cases())]:
        for files, expected_edge, _ in cases:
            with tempfile.TemporaryDirectory() as scratch:
                for name, text in files.items():
                    (Path(scratch) / name).write_text(text, encoding="utf-8")
                result = subprocess.run(
                    [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={modules}",
                     "-e", probe, arborist], cwd=scratch, stdin=subprocess.DEVNULL,
                    capture_output=True, timeout=30, check=True, env={})
                require(load(result.stdout) == dict(edge=expected_edge))


def compare_graphs(binary):
    graphs = (*peer_cases(), *optional_cases(), *root_peer_cases(), *mixed_cases())
    cases = [(files, report) for files, _, report in graphs]
    for files, expected_graph in [*cases, *version_cases()]:
        if expected_graph is not None:
            require(graph(binary, files) == expected_graph)
        else:
            payload = dict(schema=1, manifest=files[MANIFEST], lock=files[LOCK])
            held = subprocess.run([binary, "verify-npm-graph"], input=json.dumps(payload).encode(),
                                  env={}, capture_output=True, timeout=20)
            require(held.returncode == 1 and not held.stdout
                    and held.stderr == b"renovo: invalid or unsupported npm graph\n")


def compare_sibling_pins(binary, cases):
    # Give the dev edge a range that its installed version satisfies. Only
    # this pair of literals may change, including when an optional is absent.
    command = ["preview-npm-dev-pins"]
    previews = holds = 0
    for files, _, report in cases:
        manifest = load(files[MANIFEST].encode())
        lock = load(files[LOCK].encode())
        has_dev = "widget" in manifest.get("devDependencies", {})
        if has_dev:
            for root in (manifest, lock["packages"][""]):
                root["devDependencies"]["widget"] = "~1.0.0"
        request = dict(schema=1, manifest=json.dumps(manifest, indent=2) + "\n",
                       lock=json.dumps(lock, indent=2) + "\n")
        if not has_dev or report is None:
            held = subprocess.run([binary, *command], input=json.dumps(request).encode(),
                                  env={}, capture_output=True, timeout=20)
            require(held.returncode == 1 and not held.stdout
                    and held.stderr == b"renovo: invalid or unsupported npm development pin preview\n")
            holds += 1
            continue
        expected = request.copy()
        for key in ("manifest", "lock"):
            old = '"widget": "~1.0.0"'
            require(expected[key].count(old) == 1)
            expected[key] = expected[key].replace(old, '"widget": "1.0.1"')
        require(run(binary, command, request) == dict(expected, pins=1))
        require(run(binary, command, expected) == dict(expected, pins=0))
        previews += 1
    require((previews, holds) == (4, 5))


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


def compare_optional_updates(binary):
    def declare(files, name, spec, missing):
        manifest = load(files[MANIFEST].encode())
        lock = load(files[LOCK].encode())
        for root in (manifest, lock["packages"][""]):
            root["optionalDependencies"] = {name: spec}
        if missing:
            del lock["packages"]["node_modules/middle"]
        return {MANIFEST: json.dumps(manifest, indent=2) + "\n", LOCK: json.dumps(lock, indent=2) + "\n"}

    fixture = load(FIXTURE.read_bytes())
    request = fixture["request"]
    source = request["files"]
    command = ["verify-npm-update", "weekly", request["revision"]]
    for package in ("middle", "foundation"):
        request["files"] = declare(source, package, "1.0.0", False)
        require(run(binary, command, request) == declare(fixture["expected"], package, "1.0.0", False))
    # Both versions must resolve through an independent production path.
    # Removing middle also disconnects the deeper foundation declaration.
    for name, spec, missing in [
        ("middle", "1.0.0", True), ("missing", "1.0.0", False), ("middle", "^1.0.0", False),
        ("foundation", "1.0.0", True), ("foundation", "1.0.1", False),
        ("alpha", "1.0.1", False), ("widget", "1.0.1", False),
    ]:
        request["files"] = declare(source, name, spec, missing)
        held = subprocess.run([binary, *command], input=json.dumps(request).encode(),
                              env={}, capture_output=True, timeout=20)
        require(held.returncode == 1 and not held.stdout
                and held.stderr == b"renovo: invalid or unsupported npm graph\n")


def compare_optional_floors(binary):
    fixture = load(FIXTURE.read_bytes())["request"]
    command = ["verify-npm-update", "weekly", fixture["revision"]]

    def bind(package, requirement, missing=False):
        request = load(FIXTURE.read_bytes())["request"]
        request["trusted"] = []
        request["group"]["updates"] = request["group"]["updates"][:1]
        request["group"]["updates"][0]["next"] = "^1.0.1"
        approved = {}
        for file, text in request["files"].items():
            parsed = load(text.encode())
            root = parsed if file == MANIFEST else parsed["packages"][""]
            root["optionalDependencies"] = {package: requirement}
            if file == LOCK and missing:
                del parsed["packages"]["node_modules/middle"]
            request["files"][file] = json.dumps(parsed, indent=2) + "\n"
            root["dependencies"]["alpha"] = "^1.0.1"
            approved[file] = json.dumps(parsed, indent=2) + "\n"

        def hashes(files):
            return {name: hashlib.sha256(text.encode()).hexdigest() for name, text in files.items()}

        request["locked_only"] = dict(before=hashes(request["files"]), after=hashes(approved))
        return request, approved

    for name in ("middle", "foundation"):
        req, expected = bind(name, "1.0.0")
        require(run(binary, command, req) == expected)
    for name, spec, missing in [
        ("foundation", "1.0.0", True), ("missing", "1.0.0", False),
        ("foundation", "^1.0.0", False), ("foundation", "1.0.1", False),
        ("alpha", "1.0.1", False), ("widget", "1.0.1", False),
    ]:
        req, _ = bind(name, spec, missing)
        held = subprocess.run([binary, *command], input=json.dumps(req).encode(),
                              env={}, capture_output=True, timeout=20)
        require(held.returncode == 1 and not held.stdout
                and held.stderr == b"renovo: invalid or unsupported npm graph\n")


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
        compare_sibling_pins(binary, optional_cases())
        compare_sibling_pins(binary, root_peer_cases())
        compare_optional_updates(binary)
        compare_optional_floors(binary)
        if args.npm_root:
            compare_arborist(args.npm_root)
        if args.root:
            pinned(binary, args.root)
        print(json.dumps(dict(npm9_fixture_checked=bool(args.root), npm11_updates=2, unchanged_nodes=2,
                              peer_cases=4, root_peer_cases=9, mixed_cases=8, version_cases=8,
                              optional_cases=9, optional_overlap_holds=2,
                              optional_pin_previews=4, optional_pin_holds=5, peer_pin_previews=4, peer_pin_holds=5,
                              optional_updates=2, optional_update_holds=7,
                              optional_floors=2, optional_floor_holds=6,
                              arborist_checked=bool(args.npm_root))))
    except (OSError, KeyError, TypeError, ValueError, tarfile.TarError, subprocess.SubprocessError):
        sys.exit("npm graph comparison failed")


if __name__ == "__main__":
    main()
