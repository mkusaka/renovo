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
