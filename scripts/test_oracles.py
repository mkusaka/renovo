"""Integrity checks for retained upstream captures, independent of network access."""

import hashlib
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import compare
import groups_oracle
import semver_oracle


class Captures(unittest.TestCase):
    def test_explicit_monorepo_presets_and_near_misses(self):
        root = groups_oracle.FIXTURE.parent
        data = (root / "monorepos.snapshot.json").read_bytes()
        report = compare.load((root / "monorepos.reference.json").read_bytes())
        self.assertEqual(report["revision"], compare.REVISION)
        self.assertEqual(report["snapshot_sha256"], hashlib.sha256(data).hexdigest())
        sources = compare.load(data)["sources"]
        self.assertEqual(len(sources), 72)
        groups, warnings = compare.normalize(report, reference=True)
        self.assertFalse(warnings)
        self.assertEqual(groups.total(), 21)
        remaining = set(sources)
        for name, rows in groups:
            for _, datasource, package, *_ in rows:
                key = datasource + ":" + package
                remaining.remove(key)
                if package.endswith("-extra"):
                    self.assertEqual(name, "all dependencies")
                    self.assertEqual(sources[key], sources[key.removesuffix("-extra")] + "-extra")
                else:
                    expected = package.removeprefix("probe-").removesuffix("-pair").rsplit("-", 1)[0]
                    self.assertEqual(name, expected + " monorepo")
        self.assertFalse(remaining)

    def test_group_capture_bound_to_snapshot_and_inventory(self):
        snapshot = groups_oracle.FIXTURE
        report = compare.load((snapshot.parent / "groups.reference.json").read_bytes())
        self.assertEqual(report["revision"], compare.REVISION)
        self.assertEqual(report["snapshot_sha256"], hashlib.sha256(snapshot.read_bytes()).hexdigest())
        groups, warnings = compare.normalize(report, reference=True)
        self.assertFalse(warnings)
        self.assertEqual(groups.total(), 2)
        self.assertEqual(sum(len(rows) for _, rows in groups), 4)

    def test_template_capture_bound_to_snapshot_and_inventory(self):
        root = groups_oracle.FIXTURE.parent
        report = compare.load((root / "templates.reference.json").read_bytes())
        digest = hashlib.sha256((root / "templates.snapshot.json").read_bytes()).hexdigest()
        self.assertEqual(report["revision"], compare.REVISION)
        self.assertEqual(report["snapshot_sha256"], digest)
        groups, warnings = compare.normalize(report, reference=True)
        self.assertFalse(warnings)
        self.assertEqual({name for name, _ in groups}, {"npm minor", "npm b packages"})

    def test_preset_capture_bound_to_snapshot_and_inventory(self):
        root = groups_oracle.FIXTURE.parent
        report = compare.load((root / "presets.reference.json").read_bytes())
        digest = hashlib.sha256((root / "presets.snapshot.json").read_bytes()).hexdigest()
        self.assertEqual(report["revision"], compare.REVISION)
        self.assertEqual(report["snapshot_sha256"], digest)
        groups, warnings = compare.normalize(report, reference=True)
        self.assertFalse(warnings)
        self.assertEqual({name for name, _ in groups},
                         {"linters", "JS test packages", "oxlint monorepo"})
        self.assertEqual(sum(len(rows) for _, rows in groups), 6)

    def test_docker_capture_cases(self):
        path = groups_oracle.FIXTURE.parent / "docker.json"
        report = json.loads(path.read_bytes())
        self.assertEqual(report["revision"], compare.REVISION)
        self.assertEqual(report["provider"], "docker")
        self.assertEqual([(row["current"], row["releases"]) for row in report["results"]],
                         semver_oracle.DOCKER_CASES)
        for row in report["results"]:
            if row["upstream"] is not None:
                self.assertIn(row["upstream"], row["releases"])

    def test_source_capture_bound_to_inventory(self):
        root = groups_oracle.FIXTURE.parent
        report = compare.load((root / "sources.reference.json").read_bytes())
        digest = hashlib.sha256((root / "sources.snapshot.json").read_bytes()).hexdigest()
        self.assertEqual(report["revision"], compare.REVISION)
        self.assertEqual(report["snapshot_sha256"], digest)
        groups, warnings = compare.normalize(report, reference=True)
        self.assertFalse(warnings)
        self.assertEqual({name for name, _ in groups},
                         {"react monorepo", "jest monorepo", "all dependencies"})

    def test_ecosystem_capture_bound_to_inventory(self):
        root = groups_oracle.FIXTURE.parent
        report = compare.load((root / "ecosystems.reference.json").read_bytes())
        digest = hashlib.sha256((root / "ecosystems.snapshot.json").read_bytes()).hexdigest()
        self.assertEqual(report["revision"], compare.REVISION)
        self.assertEqual(report["snapshot_sha256"], digest)
        groups, warnings = compare.normalize(report, reference=True)
        self.assertFalse(warnings)
        self.assertEqual(groups.total(), 10)
        self.assertEqual({len(rows) for _, rows in groups}, {2})

    def test_semver_capture_cases(self):
        path = groups_oracle.FIXTURE.parent / "semver.json"
        report = json.loads(path.read_bytes())
        self.assertEqual(report["revision"], compare.REVISION)
        self.assertEqual(report["provider"], "semver")
        cases = [(row["current"], row["releases"]) for row in report["results"]]
        self.assertEqual(cases, semver_oracle.CASES)
        for row in report["results"]:
            self.assertEqual(row["upstream"], row["renovo"])

    def test_reject_untrusted_source_before_execution(self):
        with TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "renovate.tgz").write_bytes(b"wrong archive")
            with self.assertRaises(ValueError):
                groups_oracle.verify(root)
            with self.assertRaises(ValueError):
                semver_oracle.prepare(root, root)


if __name__ == "__main__":
    unittest.main()
