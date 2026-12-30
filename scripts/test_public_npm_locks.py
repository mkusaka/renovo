import base64
import json
import unittest

from public_npm_locks import check, coverage

SRI = "sha512-" + base64.b64encode(bytes(64)).decode()
YARN = f"""# yarn lockfile v1

"@scope/name@*", "@scope/name@^1.0.0":
  version "1.1.0"
  integrity {SRI}
"""
MANIFEST = dict(devDependencies={"@scope/name": "^1.0.0"}, peerDependencies={"@scope/name": "*"})


def document(kind, name, spec, version, suffix=""):
    config = "    configDependencies: {}\n" if kind == "packageManagerDependencies" else ""
    return f"""---
lockfileVersion: '9.0'
importers:
  .:
{config}    {kind}:
      '{name}':
        specifier: {spec}
        version: {version}{suffix}
packages:
  '{name}@{version}':
    resolution: {{integrity: {SRI}}}
snapshots:
  '{name}@{version}{suffix}': {{}}
"""


class DirectLockCoverage(unittest.TestCase):
    def test_yarn_combined_selector_and_declaration_only_peer(self):
        raw = json.dumps(MANIFEST)
        self.assertEqual(coverage(raw, "yarn.lock", YARN),
                         dict(direct=1, package_managers=0, wildcard_peers=1))
        for changed in (YARN * 2, YARN.replace("@^1.0.0", "@^1.0.1"),
                        YARN.replace("1.1.0", "2.0.0"), YARN.replace(SRI, "sha512-YWJj")):
            with self.assertRaises((ValueError, KeyError)):
                coverage(raw, "yarn.lock", changed)

    def test_pnpm_requires_matching_importer_snapshot_and_package(self):
        tools = document("packageManagerDependencies", "pnpm", "12.0.0", "12.0.0")
        deps = document("devDependencies", "@scope/name", "^1.0.0", "1.1.0", "(peer@2.0.0)")
        raw = json.dumps(MANIFEST | {"packageManager": "pnpm@12.0.0"})
        self.assertEqual(coverage(raw, "pnpm-lock.yaml", tools + deps),
                         dict(direct=1, package_managers=1, wildcard_peers=1))
        for changed in (deps + tools, tools + deps.replace("peer@2", "peer@3", 1),
                        tools + deps.replace("  .:", "  other:"), tools + deps.replace("^1", "^2"),
                        tools + deps.replace("@scope/name@1", "other@1", 1), tools + deps + deps):
            with self.assertRaises((ValueError, KeyError)):
                coverage(raw, "pnpm-lock.yaml", changed)

    def test_peer_without_matching_dev_dependency_is_not_evidence(self):
        for peers in [{"other": "*"}, {"@scope/name": ">=1"}]:
            with self.assertRaises(ValueError):
                coverage(json.dumps(MANIFEST | {"peerDependencies": peers}), "yarn.lock", YARN)

    def test_zero_major_caret_limits_and_exact_pins(self):
        check("^0.3.2", "0.3.9", SRI)
        for spec, resolved in (("^0.0.2", "0.0.3"), ("^0.3.0", "0.4.0"),
                               ("1.2.3", "1.2.4"), ("^1.2.3", "1.2.0")):
            with self.assertRaises(ValueError):
                check(spec, resolved, SRI)

    def test_double_quoted_pnpm_with_two_sections(self):
        first = document("dependencies", "direct", "1.0.0", "1.0.0")[4:].replace("'", '"')
        second = document("devDependencies", "@scope/name", "^1.0.0", "1.1.0")[4:].replace("'", '"')
        importer, rest = first.split("packages:\n")
        dev, extras = second.split("packages:\n")
        package, snapshot = rest.split("snapshots:\n")
        extra, peer = extras.split("snapshots:\n")
        locked = (importer + dev.split("  .:\n")[1] + "packages:\n" + package + extra +
                  "snapshots:\n" + snapshot + peer)
        locked = locked.replace("resolution: {integrity: " + SRI + "}",
                                "resolution:\n      {\n        integrity: " + SRI + ",\n      }")
        raw = json.dumps(MANIFEST | {"dependencies": {"direct": "1.0.0"}})
        self.assertEqual(coverage(raw, "pnpm-lock.yaml", locked)["direct"], 2)
        with self.assertRaises(ValueError):
            coverage(raw, "pnpm-lock.yaml", locked.replace("    dependencies:", "    optionalDependencies:"))

    def test_pnpm_production_peer_and_optional_range_follow_native_section_order(self):
        manifest = json.dumps(dict(optionalDependencies={"opt": "~1.2.0"},
                                   dependencies={"dep": "1.0.0"}, devDependencies={"dev": "^2.0.0"},
                                   peerDependencies={"dep": "*"}))
        blocks = [
            document("dependencies", "dep", "1.0.0", "1.0.0"),
            document("devDependencies", "dev", "^2.0.0", "2.1.0"),
            document("optionalDependencies", "opt", "~1.2.0", "1.2.3"),
        ]
        importers, packages, snapshots = [], [], []
        for block in blocks:
            importer, rest = block.split("packages:\n")
            package, snapshot = rest.split("snapshots:\n")
            importers.append(importer.split("  .:\n")[1])
            packages.append(package)
            snapshots.append(snapshot)
        lock = ("lockfileVersion: '9.0'\nimporters:\n  .:\n" + "".join(importers) +
                "packages:\n" + "".join(packages) + "snapshots:\n" + "".join(snapshots))
        lock = lock.replace("'opt@1.2.3': {}", "'opt@1.2.3':\n    optional: true")
        self.assertEqual(coverage(manifest, "pnpm-lock.yaml", lock),
                         dict(direct=3, package_managers=0, wildcard_peers=1))
        for changed in [lock.replace("1.2.3", "1.3.0"), lock.replace("1.2.3", "1.1.9"),
                        lock.replace("".join(importers[1:]), "".join(reversed(importers[1:])))]:
            with self.assertRaises(ValueError):
                coverage(manifest, "pnpm-lock.yaml", changed)
        with self.assertRaises(ValueError):
            coverage(manifest.replace('"dep": "*"', '"opt": "*"'), "pnpm-lock.yaml", lock)

    def test_cli_catalog_excludes_other_selectors_and_peers(self):
        from types import SimpleNamespace
        from unittest.mock import patch
        dep = dict(manager="npm", datasource="npm", file="package.json", name="@scope/name", current="^1.0.0")
        modes = []

        def capture(cmd, *, input, env, **kwargs):
            body = json.loads(input)
            self.assertEqual(body["releases"], {"npm:@scope/name": ["1.1.0"]})
            self.assertEqual(env, {})
            change = {"dep": dep, "next": "1.1.0"}
            group = dict(name="demo", jobs=[dict(manager="npm", updates=[change])])
            if cmd[1] == "extract":
                output = [dep]
            elif cmd[1] == "patch":
                output = {"package.json": json.dumps(MANIFEST).replace("^1.0.0", "^1.1.0")}
            else:
                self.assertEqual(cmd[1], "plan")
                modes.append(json.loads(body["config"]).get("rangeStrategy", "default"))
                output = dict(groups=[group] if body["config"] == "{}" else [], dependencies=1, warnings=[])
            return SimpleNamespace(stdout=json.dumps(output).encode())

        with patch("public_npm_locks.subprocess.run", side_effect=capture):
            other = YARN + '\ntransitive@^1.0.0:\n  version "1.2.3"\n'
            result = coverage(json.dumps(MANIFEST), "yarn.lock", other, "renovo")
            self.assertEqual(result["other_lock_entries"], 1)
            self.assertEqual(result["plans"], dict(default=1, replace=0, auto=0))
            self.assertEqual(modes, ["default", "replace", "auto"])

    def test_auto_must_not_emit_edits_or_holds_for_verified_locked_catalog(self):
        from types import SimpleNamespace
        from unittest.mock import patch
        dep = dict(manager="npm", datasource="npm", file="package.json", name="@scope/name", current="^1.0.0")

        def capture(cmd, *, input, **kwargs):
            if cmd[1] == "extract":
                return SimpleNamespace(stdout=json.dumps([dep]).encode())
            self.assertEqual(cmd[1], "plan")
            mode = json.loads(json.loads(input)["config"]).get("rangeStrategy")
            output = dict(groups=[], dependencies=1, warnings=[])
            if mode == "auto":
                output.update(changed)
            return SimpleNamespace(stdout=json.dumps(output).encode())

        for changed in [{"warnings": ["incomplete"]}, {"groups": [{"jobs": []}]}, {"dependencies": 0}]:
            with self.subTest(changed=changed), patch("public_npm_locks.subprocess.run", side_effect=capture):
                with self.assertRaises(ValueError):
                    coverage(json.dumps(MANIFEST), "yarn.lock", YARN, "renovo")
