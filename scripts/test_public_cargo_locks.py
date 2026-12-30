import json
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import public_cargo_locks as cargo

ROOT = '[package]\nname="fixture"\nversion="1.0.0"\n'
MANIFEST = ROOT + """
[target.'cfg(unix)'.dependencies]
alias = { package="lib", version="1.2.3", optional=true }
[target.'cfg(unix)'.dev-dependencies]
testlib = "2.0.0"
"""
EMPTY = 'version=4\n[[package]]\nname="fixture"\nversion="1.0.0"\n'


def package(name, version, deps=None):
    return (f'[[package]]\nname="{name}"\nversion="{version}"\nsource="{cargo.REGISTRY}"\n'
            f'checksum="{"a" * 64}"\ndependencies={json.dumps(deps or [])}\n')


LOCK = (EMPTY + 'dependencies=["lib","testlib"]\n' +
        package("lib", "1.2.3", ["shared 0.1.0"]) + package("testlib", "2.0.0", ["shared 0.2.0"]) +
        package("shared", "0.1.0") + package("shared", "0.2.0"))


def files(manifest=MANIFEST, lock=LOCK):
    return {"Cargo.toml": manifest, "Cargo.lock": lock}


class CargoLockCoverage(unittest.TestCase):
    def test_target_specific_alias_and_versioned_edges(self):
        pins, report = cargo.audit(files())
        self.assertEqual(pins, {("cfg(unix)", "dependencies", "lib", "1.2.3", True),
                                ("cfg(unix)", "dev-dependencies", "testlib", "2.0.0", False)})
        self.assertEqual(report, dict(direct=2, optional=1, target_specific=2,
                                      development=1, transitive=2))
        pins, report = cargo.audit(files(ROOT, EMPTY))
        self.assertEqual(pins, set())
        self.assertEqual(sum(report.values()), 0)

    def test_matching_name_alone_is_not_a_trusted_resolution(self):
        for bad in [LOCK.replace("1.2.3", "1.2.4"), LOCK.replace("fixture", "other"),
                    LOCK.replace("shared 0.1.0", "shared"),
                    LOCK.replace("shared 0.2.0", "shared 0.3.0"),
                    LOCK.replace(cargo.REGISTRY, "registry+https://example.invalid", 1),
                    LOCK.replace("a" * 64, "not-a-checksum", 1),
                    LOCK.replace('["lib","testlib"]', '["testlib"]'),
                    LOCK + package("unreachable", "3.0.0"), LOCK + package("lib", "1.2.3")]:
            with self.assertRaises((ValueError, KeyError)):
                cargo.audit(files(lock=bad))
        for field in ['registry="other"', 'path="local"', 'git="https://example.invalid"']:
            with self.assertRaises(ValueError):
                cargo.audit(files(MANIFEST.replace("optional=true", field)))

    def test_self_edges_use_full_resolved_identity(self):
        for edge in ["shared 0.1.0", "shared 0.2.0"]:
            # The final record in the fixture is shared 0.2.0.
            altered = LOCK.removesuffix("dependencies=[]\n") + f'dependencies=["{edge}"]\n'
            if edge == "shared 0.1.0":
                cargo.audit(files(lock=altered))
            else:
                with self.assertRaises(ValueError):
                    cargo.audit(files(lock=altered))
        loop = LOCK.replace('["shared 0.1.0"]', '["shared 0.1.0", "lib"]')
        with self.assertRaises(ValueError):
            cargo.audit(files(lock=loop))

    def test_locked_only_cli_cannot_promote_transitive_rows(self):
        pins, _ = cargo.audit(files())
        deps = [dict(file="Cargo.toml", manager="cargo", datasource="crate", name=n, current=v)
                for _, _, n, v, _ in pins]
        plan = dict(dependencies=2, groups=[], warnings=[])
        for actual, output, ok in [(deps, plan, True), (deps[:1], plan, False),
                                   (deps, plan | {"groups": [{"name": "unexpected"}]}, False),
                                   (deps, plan | {"warnings": ["missing"]}, False)]:
            with patch("public_cargo_locks.subprocess.run", side_effect=[
                SimpleNamespace(stdout=json.dumps(row).encode()) for row in (actual, output)
            ]) as run:
                if ok:
                    self.assertEqual(cargo.locked_plan("renovo", files(), pins), 0)
                else:
                    with self.assertRaises(ValueError):
                        cargo.locked_plan("renovo", files(), pins)
                for call in run.call_args_list:
                    self.assertEqual(call.kwargs["env"], {})
                    self.assertEqual(json.loads(call.kwargs["input"])["releases"],
                                     {"crate:lib": ["1.2.3"], "crate:testlib": ["2.0.0"]})
