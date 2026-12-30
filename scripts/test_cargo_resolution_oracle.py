"""Check the synthetic crate receipts and resolved membership controls offline."""
import base64
from copy import deepcopy
import io
import json
from pathlib import Path
import tarfile
from tempfile import TemporaryDirectory
import unittest

import cargo_resolution_oracle as oracle


class CargoResolution(unittest.TestCase):
    def test_vendor_and_approved_archive_have_the_same_files(self):
        with TemporaryDirectory() as work:
            root = Path(work)
            before, after = ({name: oracle.install(root, name, version)
                              for name in ("tool", "widget")} for version in ("1.0.0", "1.0.1"))
            rows = oracle.approvals(before, after, "1.0.1", "a" * 64)
            self.assertEqual([row["package"] for row in rows], ["tool", "widget"])
            for row in rows:
                name = row["package"]
                package = f"{name}-1.0.1"
                archive = base64.b64decode(row["crate_base64"], validate=True)
                self.assertEqual(row["previous_checksum"], oracle.digest(before[name]))
                self.assertEqual(row["checksum"], oracle.digest(archive))
                self.assertEqual(row["resolved_dependencies"], ["support"])
                manifest = json.loads((root / package / ".cargo-checksum.json").read_bytes())
                self.assertEqual(manifest["package"], row["checksum"])
                with tarfile.open(fileobj=io.BytesIO(archive), mode="r:gz") as tar:
                    self.assertEqual(tar.getnames(), [f"{package}/Cargo.toml", f"{package}/src/lib.rs"])
                    for path, digest in manifest["files"].items():
                        raw = (root / package / path).read_bytes()
                        self.assertEqual(tar.extractfile(f"{package}/{path}").read(), raw)
                        self.assertEqual(oracle.digest(raw), digest)

    def test_registry_identity_and_member_import_name_are_both_checked(self):
        members = [dict(name=name, id=name, dependencies=[dict(name="widget", rename="local_widget")])
                   for name in ("alpha", "beta")]
        nodes = [dict(id=item["id"], deps=[dict(name="local_widget", pkg="widget-id")]) for item in members]
        metadata = dict(packages=[*members, dict(name="widget", id="widget-id")], resolve=dict(nodes=nodes))
        oracle.check_rename(metadata)
        for item, field in [(members[0]["dependencies"][0], "rename"), (nodes[1]["deps"][0], "pkg")]:
            original = item[field]
            item[field] = "other"
            with self.assertRaises(ValueError):
                oracle.check_rename(metadata)
            item[field] = original

    def test_disabled_defaults_are_checked_on_consumers_and_resolved_crate(self):
        widget = dict(name="widget", id="widget", features={"default": ["enabled"]}, dependencies=[])
        packages = [dict(name=name, dependencies=[dict(name="widget", uses_default_features=False)])
                    for name in ("alpha", "beta")]
        node = dict(id="widget", features=["shared", "fast"])
        metadata = dict(packages=[widget, *packages], resolve=dict(nodes=[node]))
        oracle.check_disabled(metadata)
        for row in packages:
            row["dependencies"][0]["uses_default_features"] = True
            with self.assertRaises(ValueError):
                oracle.check_disabled(metadata)
            row["dependencies"][0]["uses_default_features"] = False
        node["features"].append("enabled")
        with self.assertRaises(ValueError):
            oracle.check_disabled(metadata)

    def test_shared_roles_need_the_exact_resolved_kinds(self):
        for role, expected_kinds, other in [
            ("dev", ("dev", None), "build"), ("build", ("build", None), "dev"),
            ("dev-build", ("build", "dev"), None), ("all-roles", (None, "dev", "build"), "dev"),
        ]:
            kinds = [dict(kind=kind, target=None) for kind in expected_kinds]
            beta = dict(id="beta", name="beta", dependencies=[
                dict(kind, name="widget", optional=False, features=["shared"]) for kind in kinds])
            node = dict(id="beta", deps=[dict(name="widget", dep_kinds=kinds)])
            metadata = dict(packages=[beta], resolve=dict(nodes=[node]))
            oracle.check_shared_roles(metadata, role)
            for changed in (kinds[:-1], kinds + kinds, [dict(kinds[0], kind=other), *kinds[1:]],
                            [dict(kinds[0], target="cfg(unix)"), *kinds[1:]]):
                node["deps"][0]["dep_kinds"] = changed
                with self.assertRaises(ValueError):
                    oracle.check_shared_roles(metadata, role)
            node["deps"][0]["dep_kinds"] = kinds
            beta["dependencies"][0]["features"] = ["fast"]
            with self.assertRaises(ValueError):
                oracle.check_shared_roles(metadata, role)

    def test_shared_dev_feature_is_bound_to_its_declaration(self):
        kinds = [dict(kind=kind, target=None) for kind in ("dev", None)]
        beta = dict(id="beta", name="beta", dependencies=[
            dict(kind, name="widget", optional=False, features=["shared"]) for kind in kinds])
        dev, normal = beta["dependencies"]
        dev["features"].append("fast")
        optional = dict(name="widget", features=["shared"], optional=True)
        alpha = dict(name="alpha", dependencies=[optional])
        node = dict(id="beta", deps=[dict(name="widget", dep_kinds=kinds)])
        metadata = dict(packages=[alpha, beta], resolve=dict(nodes=[node]))
        oracle.check_shared_roles(metadata, "dev-features")
        for declaration in [optional, normal, dev]:
            declaration["features"].append("fast")
            with self.assertRaises(ValueError):
                oracle.check_shared_roles(metadata, "dev-features")
            declaration["features"].pop()
        dev["features"].pop()
        with self.assertRaises(ValueError):
            oracle.check_shared_roles(metadata, "dev-features")

    def test_paired_target_kinds_are_bound_to_one_normal_edge(self):
        kinds = [dict(kind=None, target=target) for target in ("cfg(windows)", "cfg(unix)")]
        beta = dict(id="beta", name="beta", dependencies=[
            dict(kind, name="widget", optional=False) for kind in kinds])
        node = dict(id="beta", deps=[dict(name="widget", dep_kinds=kinds)])
        metadata = dict(packages=[beta], resolve=dict(nodes=[node]))
        oracle.check_target_pair(metadata)
        for changed in [kinds[:1], kinds + kinds, [dict(kinds[0], kind="dev"), kinds[1]]]:
            node["deps"][0]["dep_kinds"] = changed
            with self.assertRaises(ValueError):
                oracle.check_target_pair(metadata)
        node["deps"][0]["dep_kinds"] = kinds
        beta["dependencies"][0]["optional"] = True
        with self.assertRaises(ValueError):
            oracle.check_target_pair(metadata)

    def test_independent_resolved_graph_and_lock_both_have_to_match(self):
        archives = {name: name.encode() for name in oracle.FEATURES}
        versions = {name: "1.0.0" for name in oracle.EDGES}
        metadata = dict(workspace_members=["alpha", "beta"], workspace_default_members=["alpha"],
                        packages=[], resolve={"nodes": []})
        lock = "version = 4\n"
        for name, edges in oracle.EDGES.items():
            source = "registry" if name in archives else None
            metadata["packages"].append(dict(id=name, name=name, source=source, version="1.0.0"))
            metadata["resolve"]["nodes"].append(dict(id=name, dependencies=edges,
                                                     features=oracle.FEATURES.get(name, [])))
            lock += f'[[package]]\nname = "{name}"\nversion = "1.0.0"\ndependencies = {json.dumps(edges)}\n'
            if source:
                lock += f'source = "registry"\nchecksum = "{oracle.digest(archives[name])}"\n'
        oracle.check(lock, metadata, versions, archives, "registry")
        package_only = deepcopy(metadata)
        alpha = next(row for row in package_only["packages"] if row["name"] == "alpha")
        node = next(row for row in package_only["resolve"]["nodes"] if row["id"] == "alpha")
        alpha["dependencies"] = []
        node["dependencies"] = []
        no_edge = lock.replace('dependencies = ["widget"]\n', "", 1)
        oracle.check(no_edge, package_only, versions, archives, "registry", package_only=True)
        with self.assertRaises(ValueError):
            oracle.check(lock, package_only, versions, archives, "registry", package_only=True)
        for row in (alpha, node):
            row["dependencies"] = ["widget"]
            with self.assertRaises(ValueError):
                oracle.check(no_edge, package_only, versions, archives, "registry", package_only=True)
            row["dependencies"] = []
        mixed = deepcopy(metadata)
        tool = next(row for row in mixed["packages"] if row["name"] == "tool")
        tool["source"] = oracle.ALTERNATE
        switched = lock.replace('source = "registry"', f'source = "{oracle.ALTERNATE}"', 1)
        oracle.check(switched, mixed, versions, archives, "registry", mixed=True)
        for text, report in [(lock, mixed), (switched, metadata)]:
            with self.assertRaises(ValueError):
                oracle.check(text, report, versions, archives, "registry", mixed=True)
        with self.assertRaises(ValueError):
            oracle.check(switched, mixed, versions, archives, "registry")
        for field, value in [("workspace_members", ["alpha"]), ("workspace_default_members", ["beta"])]:
            with self.assertRaises(ValueError):
                oracle.check(lock, dict(metadata, **{field: value}), versions, archives, "registry")
        for field in ("features", "dependencies"):
            changed = deepcopy(metadata)
            tool = next(row for row in changed["resolve"]["nodes"] if row["id"] == "tool")
            tool[field] = []
            with self.assertRaises(ValueError):
                oracle.check(lock, changed, versions, archives, "registry")
        with self.assertRaises(ValueError):
            oracle.check(lock, metadata, versions, dict(archives, support=b"changed"), "registry")
