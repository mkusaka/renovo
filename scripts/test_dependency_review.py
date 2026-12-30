import unittest
from dependency_review import project, REGISTRY


class Metadata(unittest.TestCase):
    def setUp(self):
        self.dep = dict(name="demo", version="1.0.0", source=REGISTRY)
        self.item = dict(self.dep, license="MIT", manifest_path="private-marker")
        self.lock = [dict(name="renovo", version="0.1.0"),
                     dict(self.dep, checksum="a" * 64)]

    def test_only_publish_registry_identity_checksum_and_declaration(self):
        self.assertEqual(project([self.item], self.lock), {"demo@1.0.0": ["a" * 64, "MIT"]})

    def test_missing_duplicate_changed_or_unlicensed(self):
        for items in ([], [self.item, self.item], [dict(self.item, version="2.0.0")],
                      [dict(self.item, source="unknown")], [dict(self.item, license=None)]):
            with self.assertRaises((KeyError, ValueError)):
                project(items, self.lock)

    def test_local_exception_is_scoped_to_each_workspace(self):
        names = ("renovo", "renovo-fuzz")
        local = dict(name="renovo-fuzz", version="0.0.0")
        packages = [self.item, dict(local, source=None)]
        combined = [*self.lock, local]
        self.assertEqual(project(packages, combined, names), project([self.item], self.lock))
        for locked in (self.lock, [*combined, local],
                       [*self.lock, dict(local, name="unexpected")],
                       [*self.lock, dict(local, source="git+unknown")]):
            with self.assertRaises(ValueError):
                project(packages, locked, names)
        with self.assertRaises(ValueError):
            project(packages, combined)

    def test_fuzz_delta_preserves_removals_and_rejects_shared_drift(self):
        from dependency_review import fuzz_delta
        shared = project([self.item], self.lock)
        product = dict(shared, removed=["a" * 64, "MIT"])
        harness = dict(shared, added=["b" * 64, "Apache-2.0"])
        self.assertEqual(fuzz_delta(product, harness),
                         {"product_only": ["removed"], "fuzz_only": {"added": harness["added"]}})
        for drift in (["c" * 64, "MIT"], ["a" * 64, "Apache-2.0"]):
            with self.assertRaises(ValueError):
                fuzz_delta(shared, {"demo@1.0.0": drift})
