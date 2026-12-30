"""Resolve the fixed Cargo inheritance fixture using only local synthetic crates."""
import base64
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tarfile
from tempfile import TemporaryDirectory
import tomllib

from compare import load, require


ALTERNATE = "sparse+https://registry.example.invalid/"
FEATURES = {"tool": ["test-hooks"], "widget": ["shared", "fast"], "support": []}
EDGES = {"alpha": ["widget"], "beta": ["tool", "widget"],
         "tool": ["support"], "widget": ["support"], "support": []}

SPLIT_EDGES = {"alpha": ["support 1.0.0", "widget"], "beta": ["tool", "widget"],
               "tool": ["support 2.0.0"], "widget": ["support 1.0.0"],
               "support 1.0.0": [], "support 2.0.0": []}


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def install(vendor, name, version, *, split=False, with_default=False):
    # The directory source and the approved archive have identical bytes.
    package = f"{name}-{version}"
    body = f'[package]\nname = "{name}"\nversion = "{version}"\nedition = "2021"\n'
    if FEATURES[name]:
        support = "2.0.0" if split and name == "tool" else "1.0.0"
        body += f'[dependencies]\nsupport = "={support}"\n[features]\n'
        body += "".join(f"{feature} = []\n" for feature in FEATURES[name])
    if with_default and name == "widget":
        body += 'default = ["enabled"]\nenabled = []\n'
    files = {"Cargo.toml": body.encode(), "src/lib.rs": b""}
    stream = io.BytesIO()
    with tarfile.open(fileobj=stream, mode="w", format=tarfile.USTAR_FORMAT) as archive:
        for path, raw in files.items():
            item = tarfile.TarInfo(f"{package}/{path}")
            item.size = len(raw)
            archive.addfile(item, io.BytesIO(raw))
            dest = vendor / item.name
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(raw)
    data = gzip.compress(stream.getvalue(), mtime=0)
    hashes = dict(files={key: digest(raw) for key, raw in files.items()}, package=digest(data))
    (vendor / package / ".cargo-checksum.json").write_text(json.dumps(hashes))
    return data


def check(lock, metadata, versions, archives, registry, *, mixed=False, split=False, package_only=False):
    edges = SPLIT_EDGES if split else EDGES
    if package_only:
        require(not split and not mixed)
        edges = dict(EDGES, alpha=[])

    def key(row):
        if split and row["name"] == "support":
            return "support " + row["version"]
        return row["name"]

    def source(name):
        return ALTERNATE if mixed and name == "tool" else registry

    doc = tomllib.loads(lock)
    require(doc["version"] == 4 and len(doc["package"]) == len(edges))
    packages = {key(row): row for row in doc["package"]}
    require(set(packages) == set(edges))
    for name, row in packages.items():
        require(row["version"] == versions[name] and row.get("dependencies", []) == edges[name])
        if name in archives:
            require(row["source"] == source(name) and row["checksum"] == digest(archives[name]))
        else:
            require("source" not in row and "checksum" not in row)

    names = {p["id"]: key(p) for p in metadata["packages"]}
    require(len(names) == len(edges) and set(names.values()) == set(edges))
    for pkg in metadata["packages"]:
        require(pkg["version"] == versions[key(pkg)])
        require(pkg["source"] == (source(key(pkg)) if key(pkg) in archives else None))
        if package_only and pkg["name"] == "alpha":
            require(pkg["dependencies"] == [])
    require(sorted(names[i] for i in metadata["workspace_members"]) == ["alpha", "beta"])
    require([names[i] for i in metadata["workspace_default_members"]] == ["alpha"])
    nodes = metadata["resolve"]["nodes"]
    require(len(nodes) == len(names) and {n["id"] for n in nodes} == set(names))
    for node in nodes:
        name = names[node["id"]]
        require(sorted(names[i] for i in node["dependencies"]) == edges[name])
        if name in FEATURES:
            require(sorted(node["features"]) == sorted(FEATURES[name]))


def check_target_pair(metadata):
    beta, = [pkg for pkg in metadata["packages"] if pkg["name"] == "beta"]
    expected = ["cfg(unix)", "cfg(windows)"]
    declarations = [dep for dep in beta["dependencies"] if dep["name"] == "widget"]
    require(sorted(dep["target"] for dep in declarations) == expected)
    require(all(dep["kind"] is None and not dep["optional"] for dep in declarations))
    node, = [item for item in metadata["resolve"]["nodes"] if item["id"] == beta["id"]]
    edge, = [edge for edge in node["deps"] if edge["name"] == "widget"]
    require(sorted(kind["target"] for kind in edge["dep_kinds"]) == expected)
    require(all(kind["kind"] is None for kind in edge["dep_kinds"]))


ROLE_SETS = {
    "dev": (None, "dev"),
    "dev-features": (None, "dev"),
    "build": (None, "build"),
    "dev-build": ("dev", "build"),
    "all-roles": (None, "dev", "build"),
}


def check_shared_roles(metadata, role):
    require(role in ROLE_SETS)
    expected = set(ROLE_SETS[role])
    beta, = [pkg for pkg in metadata["packages"] if pkg["name"] == "beta"]
    declarations = [dep for dep in beta["dependencies"] if dep["name"] == "widget"]
    require(len(declarations) == len(expected) and {dep["kind"] for dep in declarations} == expected)
    for dep in declarations:
        features = ["shared", "fast"] if role == "dev-features" and dep["kind"] == "dev" else ["shared"]
        require(dep["target"] is None and not dep["optional"] and sorted(dep["features"]) == sorted(features))
    if role == "dev-features":
        alpha, = [pkg for pkg in metadata["packages"] if pkg["name"] == "alpha"]
        optional, = [dep for dep in alpha["dependencies"] if dep["name"] == "widget"]
        require(optional["optional"] and optional["features"] == ["shared"])
    node, = [item for item in metadata["resolve"]["nodes"] if item["id"] == beta["id"]]
    edge, = [edge for edge in node["deps"] if edge["name"] == "widget"]
    kinds = edge["dep_kinds"]
    require(len(kinds) == len(expected) and {kind["kind"] for kind in kinds} == expected)
    require(all(kind["target"] is None for kind in kinds))


def check_disabled(metadata):
    widget, = [pkg for pkg in metadata["packages"] if pkg["name"] == "widget"]
    require(widget["features"]["default"] == ["enabled"])
    consumers = [pkg["name"] for pkg in metadata["packages"] for dep in pkg["dependencies"]
                 if dep["name"] == "widget" and dep["uses_default_features"] is False]
    require(sorted(consumers) == ["alpha", "beta"])
    node, = [row for row in metadata["resolve"]["nodes"] if row["id"] == widget["id"]]
    require(sorted(node["features"]) == ["fast", "shared"])


def check_rename(metadata):
    packages = {p["name"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    for name in ("alpha", "beta"):
        member = packages[name]
        declaration, = [dep for dep in member["dependencies"] if dep["name"] == "widget"]
        require(declaration["rename"] == "local_widget")
        edge, = [dep for dep in nodes[member["id"]]["deps"] if dep["name"] == "local_widget"]
        require(edge["pkg"] == packages["widget"]["id"])


def resolve(manifest, members, version, registry, *, case="plain"):
    """No project inputs. Only the two fixed member manifests and their synthetic graph."""
    require(case in ROLE_SETS or case in {"plain", "mixed", "split", "paired", "disabled", "renamed", "owner", "package-only"})
    mixed = case == "mixed"
    split = case == "split"
    require(set(members) == {"apps/a/Cargo.toml", "apps/b/Cargo.toml"})
    require(version in ("1.0.0", "1.0.1"))
    with TemporaryDirectory() as work:
        root = Path(work)
        home, vendor = root / "cargo-home", root / "vendor"
        home.mkdir()
        config = '[source.crates-io]\nreplace-with = "fixture"\n[source.fixture]\ndirectory = '
        if mixed:
            # Both registry identities resolve entirely from the same fixed
            # directory. The invalid URL is only a source label.
            config = (f'[registries.fixture-alt]\nindex = "{ALTERNATE}"\n'
                      f'[source.fixture-alt]\nregistry = "{ALTERNATE}"\n'
                      'replace-with = "fixture"\n' + config)
        (home / "config.toml").write_text(config + json.dumps(str(vendor)) + "\n")
        (root / "Cargo.toml").write_text(manifest)
        for file, body in members.items():
            path = root / file
            (path.parent / "src").mkdir(parents=True)
            (path.parent / "src/lib.rs").write_bytes(b"")
            path.write_text(body)
        versions = {name: version if name in ("widget", "tool") else "1.0.0" for name in EDGES}
        archives = {name: install(vendor, name, versions[name], split=split, with_default=case == "disabled")
                    for name in FEATURES}
        if split:
            versions["support 1.0.0"] = versions.pop("support")
            archives["support 1.0.0"] = archives.pop("support")
            versions["support 2.0.0"] = "2.0.0"
            archives["support 2.0.0"] = install(vendor, "support", "2.0.0")
        env = {key: os.environ[key] for key in ("PATH", "HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN",
                                                 "LD_LIBRARY_PATH") if key in os.environ}
        env.update(CARGO_HOME=str(home), CARGO_NET_OFFLINE="true")

        def cargo(*args, cwd=root):
            return subprocess.run(["cargo", *args, "--offline"], cwd=cwd, env=env,
                                  stdin=subprocess.DEVNULL, check=True, timeout=30, capture_output=True).stdout

        cargo("generate-lockfile")
        lock = (root / "Cargo.lock").read_bytes()
        metadata = load(cargo("metadata", "--format-version", "1", "--locked", "--all-features"))
        require((root / "Cargo.lock").read_bytes() == lock)
        check(lock.decode(), metadata, versions, archives, registry,
              mixed=mixed, split=split, package_only=case == "package-only")
        if case == "paired":
            check_target_pair(metadata)
        elif case in ROLE_SETS:
            check_shared_roles(metadata, case)
        elif case == "disabled":
            check_disabled(metadata)
        elif case == "renamed":
            check_rename(metadata)
        elif case == "owner":
            # Running from the non-default package selects beta. The
            # inherited graph still belongs to the same virtual root.
            child = load(cargo("metadata", "--format-version", "1", "--locked", "--all-features",
                               cwd=root / "apps/b"))
            beta, = [item["id"] for item in metadata["packages"] if item["name"] == "beta"]
            require(Path(child["workspace_root"]) == Path(metadata["workspace_root"]) == root.resolve())
            require(sorted(child["workspace_members"]) == sorted(metadata["workspace_members"]))
            require(child["workspace_default_members"] == [beta] and child["resolve"]["root"] == beta)
            require((root / "Cargo.lock").read_bytes() == lock)
        return lock.decode(), archives


def approvals(before, after, version, binding, *, split=False):
    edges = SPLIT_EDGES if split else EDGES
    return [dict(package=name, version=version, workspace_sha256=binding,
                 previous_checksum=digest(before[name]), checksum=digest(after[name]),
                 resolved_dependencies=edges[name], yanked=False,
                 crate_base64=base64.b64encode(after[name]).decode()) for name in ("tool", "widget")]
