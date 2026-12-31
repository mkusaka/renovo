import hashlib
import json
from pathlib import Path
from subprocess import CompletedProcess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import public_pnpm_age as oracle


def fixture():
    settings = ("lockfileVersion: '9.0'\n\nsettings:\n  autoInstallPeers: true\n"
                "  excludeLinksFromLockfile: false")
    marker = "packages:\n" + "\n".join(f"  - {path}" for path in oracle.MEMBERS)
    result = {oracle.MARKER: marker + "\n\nallowBuilds:\n  esbuild: true\n"}
    importers = []
    for index, directory in enumerate((".", *oracle.MEMBERS)):
        path = "package.json" if directory == "." else directory + "/package.json"
        data = dict(name=f"package-{index}", scripts={"prepare": "unsupported-command"})
        parent = f"  {directory}:"
        if path in oracle.SPECS:
            spec = oracle.SPECS[path]
            pin = oracle.PINS[path]
            data["devDependencies"] = dict(prettier=spec, another="1.2.3")
            importers.append(f"{parent}\n    devDependencies:\n"
                             f"      prettier:\n        specifier: {spec}\n        version: {pin}\n"
                             "      another:\n        specifier: 1.2.3\n        version: 1.2.3")
        else:
            importers.append(f"{parent} {{}}")
        result[path] = json.dumps(data)
    names = [f"prettier@{pin}" for pin in oracle.PINS.values()] + ["another@1.2.3"]
    packages = [f"  {name}:\n    resolution: {{integrity: sha512-{'A' * 86}==}}" for name in names]
    snapshots = [f"  {name}: {{}}" for name in names]
    result[oracle.LOCK] = "\n\n".join([
        settings, "overrides:\n  another: 1.2.3", "importers:", *importers,
        "packages:", *packages, "snapshots:", *snapshots,
    ]) + "\n"
    return result


class PublicPnpmAge(unittest.TestCase):
    def test_inventory_is_fixed_to_public_manifest_lock_and_marker_blobs(self):
        inputs = oracle.inputs()
        self.assertEqual(set(inputs), {Path(path) for path in oracle.DIGESTS})
        self.assertEqual(len(inputs), 6)
        for path, (url, digest) in inputs.items():
            self.assertEqual(url, f"https://raw.githubusercontent.com/mkusaka/codex/{oracle.REVISION}/{path}")
            self.assertRegex(digest, "^[a-f0-9]{64}$")

    def test_snapshot_rejects_changed_bytes(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            blob = b"lockfileVersion: '9.0'\r\n"
            path = root / oracle.LOCK
            path.write_bytes(blob)
            with patch.dict(oracle.DIGESTS, {oracle.LOCK: hashlib.sha256(blob).hexdigest()}, clear=True):
                self.assertEqual(oracle.read_snapshot(root), {oracle.LOCK: blob.decode()})
                path.write_bytes(blob.replace(b"\r", b""))
                with self.assertRaises(ValueError):
                    oracle.read_snapshot(root)

    def test_projection_retains_importer_versions_and_discards_other_edges(self):
        original = fixture()
        result = oracle.project(original)
        self.assertEqual(set(result), set(original))
        self.assertEqual(oracle.specs(result), oracle.SPECS)
        self.assertNotIn("allowBuilds", result[oracle.MARKER])
        self.assertNotIn("overrides:", result[oracle.LOCK])
        self.assertNotIn("another", result[oracle.LOCK])
        self.assertNotIn("scripts", result[oracle.SDK])
        for path, pin in oracle.PINS.items():
            self.assertIn(f"specifier: {oracle.SPECS[path]}\n        version: {pin}", result[oracle.LOCK])
            self.assertIn(f"  prettier@{pin}: {{}}", result[oracle.LOCK])
        self.assertIn("  codex-cli: {}", result[oracle.LOCK])
        self.assertIn("  codex-rs/responses-api-proxy/npm: {}", result[oracle.LOCK])
        self.assertIn("overrides:", original[oracle.LOCK])

    def test_projection_rejects_wrong_importer_resolution(self):
        original = fixture()
        original[oracle.LOCK] = original[oracle.LOCK].replace("version: 3.6.2", "version: 3.6.1")
        with self.assertRaises(ValueError):
            oracle.project(original)

    @patch("public_pnpm_age.call")
    @patch("public_pnpm_age.subprocess.run")
    def test_exact_original_hold_rejects_unrelated_failure(self, run, call):
        call.return_value = dict(dependencies=5, groups=[
            {"name": "aged", "checked_files": sorted(oracle.PINS)},
        ])
        diagnostic = b"renovo: invalid or unsupported config\n"
        run.return_value = CompletedProcess([], 1, b"", diagnostic)
        oracle.held_original(Path("/binary"), fixture())
        for code, stderr in ((-9, diagnostic), (1, b"renovo: invalid snapshot\n")):
            run.return_value = CompletedProcess([], code, b"", stderr)
            with self.assertRaises(ValueError):
                oracle.held_original(Path("/binary"), fixture())
