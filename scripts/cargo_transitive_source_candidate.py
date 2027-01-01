"""Fixed ordinary offline Cargo direct+transitive lock update; metadata only."""
import argparse
import base64
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import tomllib

from cargo_lock_only_caret_reference import CARGO_SHA, RUSTC_SHA
from compare import require

TOP, LEAF, KEEP = "fixture-parent", "fixture-child", "fixture-keep"
TOP2 = "fixture-second-parent"
OLD, NEW = "1.0.0", "1.1.0"
ROOT = "fixture-root"
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
PACKAGES = {
    (TOP, OLD): {LEAF: "=" + OLD},
    (TOP, NEW): {LEAF: "=" + NEW},
    (LEAF, OLD): {},
    (LEAF, NEW): {},
    (KEEP, OLD): {},
}


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def manifest(name, version, deps):
    return (f'[package]\nname = "{name}"\nversion = "{version}"\nedition = "2021"\n'
            + ("\n[dependencies]\n" + "".join(f'{key} = "{value}"\n' for key, value in sorted(deps.items())) if deps else ""))


def receipt(vendor, name, version, deps):
    stem = f"{name}-{version}"
    files = {"Cargo.toml": manifest(name, version, deps).encode(), "src/lib.rs": b""}
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.USTAR_FORMAT) as archive:
        for rel, data in files.items():
            item = tarfile.TarInfo(stem + "/" + rel)
            item.size = len(data)
            archive.addfile(item, io.BytesIO(data))
            path = vendor / item.name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
    compressed = io.BytesIO()
    with gzip.GzipFile(fileobj=compressed, mode="wb", filename="", mtime=0) as stream:
        stream.write(raw.getvalue())
    blob = compressed.getvalue()
    checksum = sha(blob)
    (vendor / stem / ".cargo-checksum.json").write_text(json.dumps(
        dict(package=checksum, files={rel: sha(body) for rel, body in files.items()})))
    return dict(name=name, version=version, checksum=checksum, deps=deps,
                crate_base64=base64.b64encode(blob).decode("ascii"))


def replay(cargo, rustc, candidate=None, *, topology=False, grouped=False, split=False, overlap=False):
    require(sum((topology, grouped, overlap, split)) <= 1)
    multiple_parents = grouped or overlap or split
    child_after = "fixture-replacement" if topology else LEAF
    packages_spec = {
        (TOP, OLD): {LEAF: "=" + OLD},
        (TOP, NEW): {child_after: "=" + NEW},
        (LEAF, OLD): {},
        (child_after, NEW): {},
        (KEEP, OLD): {},
    } if topology else PACKAGES
    if multiple_parents:
        packages_spec = dict(packages_spec)
        packages_spec[(TOP2, OLD)] = {LEAF: "=" + OLD}
        packages_spec[(TOP2, NEW)] = {LEAF: "=" + NEW}
    if overlap:
        # Both old caret requirements admit 1.0, while the new selected
        # first parent's raised lower bound requires 1.1. The second
        # parent's retained lower bound admits both, not an exact pin.
        packages_spec[(TOP, OLD)] = {LEAF: "^" + OLD}
        packages_spec[(TOP2, OLD)] = {LEAF: OLD}
        packages_spec[(TOP, NEW)] = {LEAF: "^" + NEW}
        packages_spec[(TOP2, NEW)] = {LEAF: OLD}
    if split:
        # Distinct incompatible child majors become simultaneous lock rows;
        # one updated parent retains its exact old child, not a dedup claim.
        packages_spec.pop((LEAF, NEW))
        packages_spec[(LEAF, "2.0.0")] = {}
        packages_spec[(TOP, NEW)] = {LEAF: "=2.0.0"}
        packages_spec[(TOP2, NEW)] = {LEAF: "=" + OLD}
    parents = (TOP, TOP2) if multiple_parents else (TOP,)
    update_args = ("update", "--offline", "-p", TOP, "-p", TOP2) if multiple_parents else ("update", "--offline", "-p", TOP, "--precise", NEW)
    require(sha(cargo.read_bytes()) == CARGO_SHA and sha(rustc.read_bytes()) == RUSTC_SHA)
    with tempfile.TemporaryDirectory(prefix="renovo-cargo-transitive-") as temp:
        root = Path(temp)
        project, vendor, home, cargo_home, target = (root / name for name in
            ("project", "vendor", "home", "cargo-home", "target"))
        for path in (project, vendor, home, cargo_home, target):
            path.mkdir()
        (project / "src").mkdir()
        (project / "src/lib.rs").write_bytes(b"")
        (project / ".cargo").mkdir()
        (project / ".cargo/config.toml").write_text(
            '[source.crates-io]\nreplace-with = "fixture"\n[source.fixture]\ndirectory = ' + json.dumps(str(vendor)) + "\n")
        env = dict(HOME=str(home), PATH=str(cargo.parent) + ":/usr/bin:/bin", RUSTC=str(rustc),
                   CARGO_HOME=str(cargo_home), CARGO_TARGET_DIR=str(target), CARGO_NET_OFFLINE="true",
                   GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_TERMINAL_PROMPT="0")
        # Same existing ordinary fixed source profile; any unavailable preflight stops.
        preflight = subprocess.run(["/usr/bin/unshare", "-Urn", "--", "/usr/bin/python3", "-I", "-c",
            "import os;from pathlib import Path;assert os.readlink('/proc/self/ns/net')!=os.environ['HOST_NET'];"
            "assert [x.split(':')[0].strip() for x in Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in x]==['lo'];"
            "assert len(Path('/proc/net/route').read_text().splitlines())<=1"], cwd=project,
            env={"HOST_NET": os.readlink("/proc/self/ns/net")}, capture_output=True, timeout=10)
        require(preflight.returncode == 0)

        def run(*args):
            return subprocess.run(["/usr/bin/unshare", "-Urn", "--", str(cargo), *args], cwd=project,
                                  env=env, input=b"", capture_output=True, timeout=25)

        version = run("--version")
        require(version.returncode == 0 and version.stdout.startswith(b"cargo 1.101.0 "))
        manifest_file, lock = project / "Cargo.toml", project / "Cargo.lock"
        before = manifest(ROOT, "0.1.0", {**{parent: OLD for parent in parents}, KEEP: "=" + OLD})
        after = manifest(ROOT, "0.1.0", {**{parent: NEW for parent in parents}, KEEP: "=" + OLD})
        receipts = {(name, ver): receipt(vendor, name, ver, deps)
                    for (name, ver), deps in packages_spec.items() if ver == OLD}

        def observe(selected):
            child = LEAF if selected == OLD else child_after
            selected_rows = {(ROOT, "0.1.0"), (child, selected), (KEEP, OLD)} | {(parent, selected) for parent in parents}
            expected_edges = {ROOT: sorted((*parents, KEEP)), child: [], KEEP: [], **{parent: [child] for parent in parents}}
            duplicated = split and selected == NEW
            if duplicated:
                selected_rows.remove((LEAF, NEW))
                selected_rows.update(((LEAF, OLD), (LEAF, "2.0.0")))
                expected_edges = {ROOT: sorted((*parents, KEEP)), KEEP: [], TOP: [LEAF + " 2.0.0"],
                                  TOP2: [LEAF + " " + OLD], LEAF + " " + OLD: [], LEAF + " 2.0.0": []}

            def identity(row):
                return row["name"] + " " + row["version"] if duplicated and row["name"] == LEAF else row["name"]

            raw = lock.read_bytes()
            result = run("metadata", "--offline", "--locked", "--format-version", "1")
            require(result.returncode == 0 and lock.read_bytes() == raw)
            metadata = json.loads(result.stdout)
            packages = {row["id"]: row for row in metadata["packages"]}
            require(len(packages) == len(metadata["packages"]) == len(selected_rows))
            require({(row["name"], row["version"]) for row in packages.values()} ==
                    selected_rows)
            resolve = metadata["resolve"]
            require(resolve["root"] in packages and packages[resolve["root"]]["name"] == ROOT)
            edges = {identity(packages[node["id"]]): sorted(identity(packages[dep]) for dep in node["dependencies"])
                     for node in resolve["nodes"]}
            require(len(resolve["nodes"]) == len(selected_rows) and edges == expected_edges)
            parsed = tomllib.loads(raw.decode("utf-8"))
            rows = parsed["package"]
            require(parsed["version"] == 4 and len(rows) == len(selected_rows))
            require({(row["name"], row["version"]) for row in rows} ==
                    selected_rows)
            for row in rows:
                name, ver = row["name"], row["version"]
                require(row.get("dependencies", []) == edges[identity(row)])
                if name == ROOT:
                    require("source" not in row and "checksum" not in row)
                else:
                    require(row["source"] == REGISTRY and row["checksum"] == receipts[(name, ver)]["checksum"])
            require(str(root).encode() not in raw)
            return dict(lock=raw.decode("utf-8"), nodes=sorted((row["name"], row["version"]) for row in packages.values()), edges=edges)

        manifest_file.write_text(before)
        require(run("generate-lockfile", "--offline").returncode == 0)
        old = observe(OLD)
        for (name, ver), deps in packages_spec.items():
            if (name, ver) not in receipts:
                receipts[(name, ver)] = receipt(vendor, name, ver, deps)
        manifest_file.write_text(after)
        stale = run("metadata", "--offline", "--locked", "--format-version", "1")
        require(stale.returncode != 0 and lock.read_text() == old["lock"] and manifest_file.read_text() == after)
        update = run(*update_args)
        require(update.returncode == 0 and manifest_file.read_text() == after)
        new = observe(NEW)
        require(old["lock"] != new["lock"] and (old["edges"] != new["edges"] if (topology or split) else old["edges"] == new["edges"]))
        require(run(*update_args).returncode == 0)
        repeated = observe(NEW)
        require(repeated == new and manifest_file.read_text() == after)
        if candidate is not None:
            # Use exact bytes from the independently created disposable Git
            # candidate, not a newly rendered approximation.
            require(candidate == {"Cargo.toml": after, "Cargo.lock": new["lock"]})
            manifest_file.write_text(candidate["Cargo.toml"])
            lock.write_text(candidate["Cargo.lock"])
            require(observe(NEW) == new and manifest_file.read_text() == after)
        # Existing separate fixture covers lock-only and exact pin semantics. This
        # source is a manifest+lock ordinary transaction in either separately selected scope.
        return dict(schema=1, cargo_sha256=CARGO_SHA, rustc_sha256=RUSTC_SHA,
                    cargo_version="1.101.0", network_namespace=True, builds=0, registry_requests=0,
                    before=dict(manifest=before, **old), after=dict(manifest=after, **new),
                    recorded_receipts=list(receipts.values()), unchanged_keep=True, unchanged_graph_topology=not (topology or split),
                    stale_locked_hold=1, old_new_locked=2, repeat_byte_noop=1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cargo", type=Path, required=True)
    parser.add_argument("--rustc", type=Path, required=True)
    parser.add_argument("--capture", type=Path, required=True)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--topology", action="store_true", help="separate replacement-child source scope")
    mode.add_argument("--grouped", action="store_true", help="separate two-parent shared child source scope")
    mode.add_argument("--overlap", action="store_true", help="separate two-parent shared child caret-overlap source scope")
    mode.add_argument("--split", action="store_true", help="separate two-parent incompatible major child source scope")
    args = parser.parse_args()
    result = replay(args.cargo.resolve(strict=True), args.rustc.resolve(strict=True), topology=args.topology, grouped=args.grouped, overlap=args.overlap, split=args.split)
    with args.capture.open("x", encoding="utf-8") as handle:
        json.dump(result, handle, sort_keys=True, indent=2)
        handle.write("\n")
    print(json.dumps({k: v for k, v in result.items() if k not in ("before", "after", "recorded_receipts")}, sort_keys=True))


if __name__ == "__main__":
    main()
