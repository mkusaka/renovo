"""Exercise the pnpm replay driver without requiring a package manager."""
import base64
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tarfile
import tempfile
import unittest
from unittest.mock import patch

import pnpm_oracle as oracle


class RegistryFixtures(unittest.TestCase):
    def test_loopback_routes_and_receipts_match_the_archives(self):
        updated = ("renovo-fixture-a", "@renovo-fixture/dev")
        extra = "renovo-fixture-a-extra"
        registry = "http://127.0.0.1:1234"
        blobs = {}
        for name in (*updated, extra):
            versions = ["1.0.0"] if name == extra else ["1.0.0", "1.1.0"]
            blobs[name] = {version: oracle.archive(name, version) for version in versions}
            pack = json.loads(oracle.metadata(registry, name, blobs[name]))
            self.assertEqual(pack["name"], name)
            self.assertEqual(pack["dist-tags"]["latest"], versions[-1])
            for version, blob in blobs[name].items():
                with tarfile.open(fileobj=io.BytesIO(blob), mode="r:gz") as archive:
                    item, = archive.getmembers()
                    self.assertEqual(item.name, "package/package.json")
                    self.assertTrue(item.isfile())
                    self.assertEqual(json.load(archive.extractfile(item)), dict(name=name, version=version))
                leaf = name.rsplit("/", 1)[-1]
                digest = "sha512-" + base64.b64encode(hashlib.sha512(blob).digest()).decode()
                dist = dict(tarball=f"{registry}/{name}/-/{leaf}-{version}.tgz", integrity=digest)
                self.assertEqual(pack["versions"][version], dict(name=name, version=version, dist=dist))
        tx = oracle.transaction(oracle.shared_files("1.0.0"), blobs)
        self.assertEqual(tuple(item["package"] for item in tx["trusted"]), updated)
        for receipt, item in zip(tx["trusted"], tx["archives"], strict=True):
            name = receipt["package"]
            leaf = name.rsplit("/", 1)[-1]
            self.assertEqual(receipt["resolved"], f"https://registry.npmjs.org/{name}/-/{leaf}-1.1.0.tgz")
            self.assertEqual(item["package"], name)
            raw = base64.b64decode(item["tgz_base64"], validate=True)
            self.assertEqual(raw, blobs[name]["1.1.0"])
            digest = "sha512-" + base64.b64encode(hashlib.sha512(raw).digest()).decode()
            self.assertEqual(receipt["integrity"], digest)
        before = json.loads(tx["files"]["apps/web/package.json"])
        after = json.loads(oracle.shared_files("1.1.0")["apps/web/package.json"])
        self.assertEqual(before["devDependencies"], {updated[0]: "1.0.0", extra: "1.0.0"})
        self.assertEqual(after["devDependencies"], {updated[0]: "1.1.0", extra: "1.0.0"})


class BackedPeers(unittest.TestCase):
    def exercise(self, fault=None):
        locks = {version: version for version in (oracle.OLD, oracle.NEW)}
        checked = []

        def frozen(directory, *args):
            self.assertTrue({"--offline", "--lockfile-only", "--frozen-lockfile",
                             "--ignore-scripts", "--ignore-pnpmfile"}.issubset(args))
            package = json.loads((directory / "package.json").read_bytes())
            self.assertEqual(package["peerDependencies"], {oracle.PACKAGE: "*", oracle.DEV: "*"})
            self.assertEqual(package["peerDependenciesMeta"], {oracle.PACKAGE: {"optional": True},
                                                               oracle.DEV: {"optional": False}})
            self.assertEqual(package["optionalDependencies"], {})
            self.assertEqual((directory / "pnpm-lock.yaml").read_text(), package["dependencies"][oracle.PACKAGE])

        def cli(argv, **kwargs):
            self.assertEqual(argv, ["cli", "verify-pnpm", "trial", "a" * 40])
            self.assertEqual(kwargs["env"], {})
            files = json.loads(kwargs["input"])["files"]
            package = json.loads(files["package.json"])
            peers = package["peerDependencies"]
            spec = peers[oracle.PACKAGE]
            checked.append(spec)
            if spec in ("^1.1.0", "~1.0.0", "~1.0.0 || ~1.2.0") and fault != "ignore":
                return subprocess.CompletedProcess(argv, 1, b"partial" if fault == "partial" else b"",
                                                   b"renovo: invalid pnpm transaction\n")
            package["dependencies"][oracle.PACKAGE] = oracle.NEW
            package["devDependencies"][oracle.DEV] = oracle.NEW
            if fault == "rewrite":
                peers[oracle.PACKAGE] = oracle.NEW
            if fault == "metadata":
                del package["peerDependenciesMeta"]
            output = {"package.json": json.dumps(package, indent=2) + "\n", "pnpm-lock.yaml": oracle.NEW}
            return subprocess.CompletedProcess(argv, 0, json.dumps(output).encode(), b"")

        blobs = {name: {oracle.NEW: b"fixture"} for name in (oracle.PACKAGE, oracle.DEV)}
        with tempfile.TemporaryDirectory() as scratch, patch.object(oracle.subprocess, "run", side_effect=cli):
            result = oracle.wildcard_peers(frozen, "cli", Path(scratch), "local", blobs, locks)
        self.assertEqual(result, dict(peers=2, frozen=2, updates=2, range_checks=5))
        self.assertEqual(checked, ["*", "^1.0.0", "^1.1.0", "~1.0.0", "~1.0.0 || ~1.1.0", "~1.0.0 || ~1.2.0"])

    def test_old_and_new_pins_are_covered_without_rewriting_the_peer(self):
        self.exercise()
        for fault in ("ignore", "partial", "rewrite", "metadata"):
            with self.subTest(fault=fault), self.assertRaises(ValueError):
                self.exercise(fault)


class OptionalReplay(unittest.TestCase):
    def check_cases(self, fault=None):
        pairs = {}
        for version in (oracle.OLD, oracle.NEW):
            package = json.loads(oracle.manifest(version))
            package["optionalDependencies"] = package.pop("dependencies")
            lock = (f"      {oracle.OTHER}:\n        specifier: {oracle.OLD}\n"
                    f"      {oracle.PACKAGE}:\n        specifier: {version}\n")
            pairs[version] = {"package.json": json.dumps(package), "pnpm-lock.yaml": lock}

        def run(directory, *args):
            self.assertEqual(args, ("install", "--registry=local", "--offline", "--frozen-lockfile",
                                    "--ignore-scripts", "--ignore-pnpmfile"))
            for package in (oracle.OTHER, oracle.PACKAGE, oracle.DEV):
                file = directory / "node_modules" / package / "package.json"
                file.parent.mkdir(parents=True)
                version = oracle.OLD if package == oracle.OTHER else oracle.NEW
                if fault == "stale" and package == oracle.PACKAGE:
                    version = oracle.OLD
                file.write_text(json.dumps(dict(name=package, version=version)))

        def cli(args, **options):
            self.assertEqual(options["env"], {})
            request = json.loads(options["input"])
            if args[1] == "verify-pnpm":
                self.assertEqual(request["files"], pairs[oracle.OLD])
                result = pairs[oracle.NEW]
            else:
                self.assertEqual(args[1], "preview-pnpm-dev-pins")
                package = json.loads(request["manifest"])
                self.assertEqual(package["optionalDependencies"][oracle.PACKAGE], "^" + oracle.NEW)
                self.assertEqual(package["devDependencies"][oracle.OTHER], "~" + oracle.OLD)
                package["devDependencies"][oracle.OTHER] = oracle.OLD
                if fault == "pin_optional":
                    package["optionalDependencies"][oracle.PACKAGE] = oracle.NEW
                lock = request["lock"].replace("specifier: ~", "specifier: ")
                if fault == "edit_lock":
                    lock = lock.replace("specifier: ^", "specifier: ")
                result = dict(schema=1, manifest=json.dumps(package), lock=lock, pins=1)
            return subprocess.CompletedProcess(args, 0, json.dumps(result).encode(), b"")

        blobs = {name: {oracle.NEW: b"fixture"} for name in (oracle.PACKAGE, oracle.DEV)}
        with tempfile.TemporaryDirectory() as scratch, patch.object(oracle.subprocess, "run", side_effect=cli):
            result = oracle.optional_leaves(run, "cli", Path(scratch), "local", blobs, pairs)
        self.assertEqual(result, dict(updated=2, optional=1, frozen_offline=1, development_pins=1))

    def test_optional_install_and_development_projection(self):
        self.check_cases()
        for fault in ("stale", "pin_optional", "edit_lock"):
            with self.subTest(fault=fault), self.assertRaises(ValueError):
                self.check_cases(fault)


class Membership(unittest.TestCase):
    def check_cases(self, omit_catalog):
        catalogs = []

        def members(directory, *args):
            self.assertEqual(args, ("-r", "list", "--depth=-1", "--json"))
            source = (directory / "pnpm-workspace.yaml").read_text()
            paths = ["apps/a"]
            if "!apps/docs" not in source:
                paths.append("apps/docs")
            if "apps/**" in source:
                paths.extend(["apps", "apps/a/sub"])
            if source.startswith('packages:\n- "."\n'):
                paths.clear()
            if (directory / "package.json").is_file():
                paths.append(".")
            return json.dumps([{"path": str(directory / folder)} for folder in paths])

        def plan(argv, **options):
            self.assertEqual(argv, ["offline-cli", "plan"])
            self.assertEqual(options["env"], {})
            request = json.loads(options["input"])
            marker = "pnpm-workspace.yaml"
            root = "package.json" if "package.json" in request["files"] else marker
            paths = json.loads(members(options["cwd"], "-r", "list", "--depth=-1", "--json"))
            affected = [str(Path(p["path"]).relative_to(options["cwd"]) / "package.json") for p in paths]
            selected = sorted(set(affected) - {"package.json"})
            if "catalog:" in request["files"][marker]:
                self.assertEqual(request["releases"]["npm:@scope/name"], [oracle.NEW])
                self.assertEqual(request["releases"]["npm:react"], ["18.0.0"])
                catalogs.append(root)
                if not omit_catalog:
                    affected.append(marker)
            shared = dict(affected_groups={"tools": sorted(affected)},
                          blockers=["shared_resolution_disabled", "missing_base_lock"])
            owner = dict(manager="pnpm", lockfile="pnpm-lock.yaml", members=selected,
                         manifest=root, shared_lock=shared)
            report = dict(warnings=[], workspaces=[owner])
            return subprocess.CompletedProcess(argv, 0, json.dumps(report).encode(), b"")

        with tempfile.TemporaryDirectory() as scratch, patch.object(oracle.subprocess, "run", side_effect=plan):
            self.assertEqual(oracle.workspace_members(members, "offline-cli", Path(scratch)), 8)
        self.assertCountEqual(catalogs, ["package.json", "pnpm-workspace.yaml"])

    def test_both_catalog_positions_are_replayed(self):
        self.check_cases(False)

    def test_missing_marker_from_affected_paths_is_a_failure(self):
        with self.assertRaises(ValueError):
            self.check_cases(True)


class Importers(unittest.TestCase):
    def check_cases(self, ignore_stale):
        def generate(directory, *args):
            self.assertEqual(args, ("install", "--offline", "--lockfile-only",
                                    "--ignore-scripts", "--ignore-pnpmfile"))
            prefix = "  .: {}\n" if (directory / "package.json").is_file() else ""
            lock = ("lockfileVersion: '9.0'\n\nimporters:\n\n" + prefix +
                    "  apps/cli:\n    dependencies:\n      lib:\n"
                    "        specifier: workspace:*\n        version: link:../lib\n\n"
                    "  apps/lib: {}\n")
            (directory / "pnpm-lock.yaml").write_text(lock)

        def plan(argv, **options):
            self.assertEqual(argv, ["offline-cli", "plan"])
            self.assertEqual(options["env"], {})
            request = json.loads(options["input"])
            marker, lock = "pnpm-workspace.yaml", "pnpm-lock.yaml"
            self.assertEqual(request["releases"], {"npm:" + oracle.PACKAGE: [oracle.NEW]})
            original = (options["cwd"] / lock).read_text()
            blockers = ["shared_resolution_disabled"]
            if not ignore_stale and request["files"][lock] != original:
                blockers.append("unverified_pnpm_importers")
            shared = dict(affected_groups={"tools": [marker]}, conflicts=[], blockers=blockers)
            owner = dict(manager="pnpm", members=["apps/cli/package.json", "apps/lib/package.json"],
                         manifest="package.json" if "package.json" in request["files"] else marker,
                         lockfile=lock, shared_lock=shared)
            return subprocess.CompletedProcess(argv, 0, json.dumps(dict(workspaces=[owner])).encode(), b"")

        with tempfile.TemporaryDirectory() as scratch, patch.object(oracle.subprocess, "run", side_effect=plan):
            self.assertEqual(oracle.workspace_importers(generate, "offline-cli", Path(scratch)), 10)

    def test_generated_lock_and_four_stale_variants_for_each_root(self):
        self.check_cases(False)

    def test_undetected_stale_importer_is_a_failure(self):
        with self.assertRaises(ValueError):
            self.check_cases(True)


class PeerImporters(unittest.TestCase):
    def check_cases(self, error_code=b"ERR_PNPM_OUTDATED_LOCKFILE", leak=False, crlf=False):
        name = oracle.OTHER
        original = f"      {name}:\n        specifier: {oracle.OLD}\n"
        specs = []

        def frozen(directory, *args):
            self.assertEqual(args, ("install", "--registry=local", "--offline", "--lockfile-only",
                                    "--frozen-lockfile", "--ignore-scripts", "--ignore-pnpmfile"))
            package = json.loads((directory / "package.json").read_text())
            key, = package["peerDependencies"]
            specs.append(package["peerDependencies"][key])
            if crlf:
                lock = directory / "pnpm-lock.yaml"
                lock.write_bytes(lock.read_bytes().replace(b"\n", b"\r\n"))
            if key != name:
                raise subprocess.CalledProcessError(1, args, stderr=error_code)

        def preview(argv, **options):
            self.assertEqual(argv, ["offline-cli", "preview-pnpm-dev-pins"])
            self.assertEqual(options["env"], {})
            request = json.loads(options["input"])
            package = json.loads(request["manifest"])
            self.assertEqual(request["lock"], original.replace("specifier: ", "specifier: ^"))
            if name not in package["peerDependencies"]:
                error = b"renovo: invalid or unsupported pnpm development pin preview\n"
                return subprocess.CompletedProcess(argv, 1, b"partial" if leak else b"", error)
            package["devDependencies"][name] = oracle.OLD
            result = dict(schema=1, pins=1, lock=original, manifest=json.dumps(package))
            return subprocess.CompletedProcess(argv, 0, json.dumps(result).encode(), b"")

        with tempfile.TemporaryDirectory() as scratch, patch.object(oracle.subprocess, "run", side_effect=preview):
            self.assertEqual(oracle.peer_importers(frozen, "offline-cli", Path(scratch), "local", original), 6)
        self.assertEqual(specs, ["*", "catalog:", "workspace:*"] * 2)

    def test_bound_and_unbound_peer_importers(self):
        self.check_cases()

    def test_frozen_check_must_not_change_line_endings(self):
        with self.assertRaises(ValueError):
            self.check_cases(crlf=True)

    def test_cache_miss_or_partial_preview_is_not_a_successful_hold(self):
        with self.assertRaises(ValueError):
            self.check_cases(error_code=b"ERR_PNPM_NO_OFFLINE_META")
        with self.assertRaises(ValueError):
            self.check_cases(leak=True)


class SharedUpdate(unittest.TestCase):
    def check_cases(self, defect=None, *, mixed=False, virtual=False):
        third = "apps/worker/package.json" if virtual else "package.json"
        calls = []
        def pnpm(directory, *args):
            self.assertTrue({"--offline", "--lockfile-only", "--ignore-scripts",
                             "--ignore-pnpmfile", "--registry=local"}.issubset(args))
            self.assertEqual((directory / "package.json").is_file(), not virtual)
            marker = (directory / "pnpm-workspace.yaml").read_text()
            prefix = "packages:\n- " if virtual else "packages: [" if mixed else "packages:\n  - "
            self.assertTrue(marker.startswith(prefix))
            worker = json.loads((directory / third).read_bytes())
            version = worker["devDependencies"][oracle.DEV]
            self.assertEqual(worker.get("optionalDependencies"), {"idle": "workspace:~"} if virtual else None)
            api = json.loads((directory / "apps/api/package.json").read_bytes())
            self.assertEqual(worker.get("dependencies"), {"idle": "workspace:^1.0.0"} if mixed and not virtual else None)
            self.assertEqual(api["dependencies"].get("root"), "workspace:1.0.0" if mixed and not virtual else None)
            self.assertEqual(api["dependencies"].get("idle"), "workspace:*" if virtual else None)
            self.assertEqual(api.get("peerDependencies"), {oracle.PACKAGE: "*"} if mixed else None)
            web = json.loads((directory / "apps/web/package.json").read_bytes())
            role = "optionalDependencies" if mixed else "devDependencies"
            self.assertEqual(web["devDependencies"].get("idle"), "workspace:^" if virtual else None)
            if mixed and not virtual:
                self.assertEqual(web[role]["root"], "workspace:~1.0.0")
            self.assertEqual(web[role][oracle.PACKAGE], version)
            self.assertEqual(web["devDependencies"][oracle.OTHER], oracle.OLD)
            lock = directory / "pnpm-lock.yaml"
            if "--frozen-lockfile" in args:
                self.assertEqual(lock.read_text(), oracle.NEW)
                if defect == "drift":
                    lock.write_bytes(b"changed")
            else:
                lock.write_text(version)
            calls.append(version)

        def cli(args, **options):
            self.assertEqual(options["env"], {})
            data = json.loads(options["input"])
            files = data["files"]
            root, api, web = third, "apps/api/package.json", "apps/web/package.json"
            if args[1] == "plan":
                paths = [api, web, root]
                jobs = []
                for path in sorted(paths, key=lambda p: Path(p).parent.as_posix()):
                    name = oracle.DEV if path == root else oracle.PACKAGE
                    dep = dict(manager="npm", datasource="npm", file=path, name=name, current=oracle.OLD)
                    jobs.append(dict(manager="npm", workspace=Path(path).parent.as_posix(),
                                     updates=[dict(dep=dep, next=oracle.NEW)]))
                if defect == "merged":
                    jobs[1]["workspace"] = "."
                lock = dict(affected_groups={"trial": paths}, conflicts=[], blockers=["shared_resolution_disabled"])
                owner = dict(manager="pnpm", members=[api, "apps/idle/package.json", web],
                             manifest="package.json", lockfile="pnpm-lock.yaml", shared_lock=lock)
                if virtual:
                    owner["members"].append(third)
                    owner["manifest"] = "pnpm-workspace.yaml"
                if defect == "wrong_lock":
                    owner["lockfile"] = "apps/web/pnpm-lock.yaml"
                checked = paths[1:] if defect == "partial_check" else paths
                group = dict(name="trial", jobs=jobs, checked_files=checked)
                out = dict(warnings=[], groups=[group], workspaces=[owner],
                           dependencies=5 if defect == "extra_lookup" else 4)
            else:
                self.assertEqual(args, ["cli", "verify-pnpm-workspace", "trial", "a" * 40])
                self.assertEqual(len(data["archives"]), 2)
                self.assertNotIn("candidates", data)
                partial = len(data["trusted"]) == 2
                stale = files["pnpm-lock.yaml"] == oracle.NEW
                positional = isinstance(data["archives"][0], list)
                unknown = "unexpected" in data["group"]["updates"][0]["dep"]
                if ((partial and defect != "partial") or (stale and defect != "stale")
                        or (positional and defect != "positional") or (unknown and defect != "unknown")):
                    return subprocess.CompletedProcess(args, 1, b"", b"renovo: invalid pnpm workspace transaction\n")
                wanted = oracle.shared_files(oracle.NEW, mixed=mixed, virtual=virtual)
                out = {k: v for k, v in wanted.items() if k in (root, api, web)}
                out["pnpm-lock.yaml"] = oracle.NEW
                if defect == "idle":
                    out["apps/idle/package.json"] = files["apps/idle/package.json"]
            return subprocess.CompletedProcess(args, 0, json.dumps(out).encode(), b"")

        blobs = {name: {oracle.NEW: b"fixture"} for name in [oracle.DEV, oracle.PACKAGE]}
        with tempfile.TemporaryDirectory() as scratch, patch.object(oracle.subprocess, "run", side_effect=cli):
            result = oracle.shared_update(pnpm, "cli", Path(scratch), "local", blobs, mixed=mixed, virtual=virtual)
        self.assertEqual(calls, [oracle.OLD, oracle.NEW, oracle.NEW])
        self.assertEqual(result, dict(importers=4, archives=2, updates=3, changed_files=4, negative_cases=4))

    def test_planner_to_frozen_workspace(self):
        self.check_cases()

    def test_explicit_virtual_workspace(self):
        self.check_cases(virtual=True)

    def test_one_optional_and_one_required_consumer(self):
        self.check_cases(mixed=True)

    def test_partial_stale_or_overbroad_transaction_fails(self):
        for defect in ("merged", "idle", "partial", "stale", "drift", "positional", "unknown",
                       "wrong_lock", "partial_check", "extra_lookup"):
            with self.subTest(defect=defect), self.assertRaises(ValueError):
                self.check_cases(defect)


class DivergentUpdate(unittest.TestCase):
    def exercise(self, defect=None):
        api = "apps/api/package.json"
        web = "apps/web/package.json"
        lock = "pnpm-lock.yaml"

        def state(files):
            return (json.loads(files[api])["dependencies"][oracle.PACKAGE],
                    json.loads(files[web])["devDependencies"][oracle.PACKAGE])

        def pnpm(directory, *args):
            self.assertTrue({"--offline", "--lockfile-only", "--ignore-scripts",
                             "--ignore-pnpmfile", "--registry=local"}.issubset(args))
            files = {path: (directory/path).read_text() for path in (api, web)}
            expected = ":".join(state(files))
            target = directory/lock
            if "--frozen-lockfile" in args:
                self.assertEqual(target.read_text(), expected)
                if defect == "frozen":
                    target.write_text("changed")
            else:
                target.write_text(expected)

        update = dict(dep=dict(manager="npm", datasource="npm", file=api,
                               name=oracle.PACKAGE, current=oracle.OLD), next=oracle.NEW)

        def cli(argv, **options):
            self.assertEqual(options["env"], {})
            data = json.loads(options["input"])
            files = data["files"]
            current, alternate = state(files)
            if argv[1] == "plan":
                owner = dict(shared_lock=dict(blockers=["shared_resolution_disabled"]))
                groups = [dict(checked_files=[api], jobs=[dict(updates=[update])])]
                if current == oracle.NEW and defect != "replan":
                    groups = []
                if defect == "wrong_owner":
                    owner["shared_lock"]["blockers"] = []
                result = dict(groups=groups, warnings=[], workspaces=[owner])
            else:
                self.assertEqual(argv, ["cli", "verify-pnpm-workspace", "trial", "a"*40])
                self.assertEqual(data["group"]["updates"], [update])
                self.assertEqual([row["file"] for row in data["trusted"]], [api])
                self.assertEqual([row["package"] for row in data["archives"]], [oracle.PACKAGE])
                manifest = files[api].replace(
                    json.dumps(oracle.PACKAGE)+": "+json.dumps(oracle.OLD),
                    json.dumps(oracle.PACKAGE)+": "+json.dumps(oracle.NEW))
                result = {api: manifest, lock: oracle.NEW+":"+alternate}
                if defect == "other":
                    result[web] = files[web]
                if defect == "digest":
                    result[lock] = oracle.NEW+":"+oracle.NEW
            return subprocess.CompletedProcess(argv, 0, json.dumps(result).encode(), b"")

        with tempfile.TemporaryDirectory() as scratch, patch.object(oracle.subprocess, "run", side_effect=cli), \
                patch.object(oracle, "local_workspace_branch") as local:
            blobs = {p: {oracle.NEW: oracle.archive(p, oracle.NEW)}
                     for p in (oracle.PACKAGE, oracle.DEV)}
            self.assertEqual(oracle.divergent_shared_update(pnpm, "cli", Path(scratch), "local", blobs),
                             dict(cases=2, frozen_offline=2, unchanged_importers=2,
                                  local_branches=2, remote_stage_holds=2))
            self.assertEqual([call.args[-1] for call in local.call_args_list], ["sha1", "sha256"])

    def test_independent_workspace_cases_and_guards(self):
        self.exercise()
        for defect in ("other", "digest", "frozen", "replan", "wrong_owner"):
            with self.subTest(defect=defect), self.assertRaises(ValueError):
                self.exercise(defect)
