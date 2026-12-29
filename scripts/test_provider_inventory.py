"""Inventory drift must be reviewed whenever fixtures or the reference pin change."""

import re
import unittest

import provider_inventory as inventory


class InventoryTest(unittest.TestCase):
    def test_checked_in_report(self):
        self.assertEqual(inventory.REPORT.read_text(encoding="utf-8"), inventory.render())

    def test_duplicate_or_truncated_inventory(self):
        with self.assertRaises(ValueError):
            inventory.upstream_ids("## Manager (2)\n\n`npm`, `npm`\n", "Manager")
        with self.assertRaises(ValueError):
            inventory.upstream_ids("## Manager (3)\n\n`npm`, `cargo`\n", "Manager")
        with self.assertRaises(ValueError):
            inventory.unique_object([("npm", 1), ("npm", 2)])

    def test_separate_adapters_cover_the_delta_without_double_counting(self):
        upstream = (inventory.ROOT / "docs" / "upstream.md").read_text(encoding="utf-8")
        names = inventory.upstream_ids(upstream, "Manager")
        fixtures = inventory.fixture_ids(inventory.ROOT)["Manager"]
        self.assertEqual(names - fixtures, set(inventory.SEPARATE))
        for test, _ in inventory.SEPARATE.values():
            self.assertTrue((inventory.ROOT / "tests" / test).is_file(), test)

    def test_provider_table_documents_each_manager(self):
        path = inventory.ROOT / "docs" / "providers.md"
        documented = set()
        route_table = (inventory.ROOT / "src" / "isolation" / "lookup.rs").read_text(encoding="utf-8")
        routes = set(re.findall(r'\("([^"]+)", "([^"]+)"\)', route_table))
        fixtures = inventory.fixture_ids(inventory.ROOT)
        header = "| Manager | Manifest | Example lookup key | Coverage |"
        doc = path.read_text(encoding="utf-8")
        self.assertEqual(doc.count(header), 1)
        table = doc.split(header + "\n", 1)[1].split("\n\n", 1)[0].splitlines()
        self.assertEqual(table[0], "| --- | --- | --- | --- |")
        for line in table[1:]:
            _, managers, _, example, _, _ = line.split("|")
            names = {name.strip() for name in managers.split(",")}
            sources = set(re.findall(r"`([a-z0-9-]+):[^`]+`", example))
            for name in names:
                self.assertTrue(any((name, source) in routes for source in sources), name)
            for source in sources:
                self.assertIn(source, fixtures["Datasource"])
                self.assertTrue(any((name, source) in routes for name in names), source)
            documented.update(names)
            self.assertRegex(example.strip(), r"^`[a-z0-9-]+:[^`]+`")
        self.assertEqual(fixtures["Manager"], documented)
