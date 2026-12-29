"""Inventory drift must be reviewed whenever fixtures or the reference pin change."""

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

    def test_provider_table_documents_each_manager(self):
        path = inventory.ROOT / "docs" / "providers.md"
        documented = set()
        for line in path.read_text(encoding="utf-8").splitlines():
            if not line.startswith("| ") or line.startswith(("| ---", "| Manager |")):
                continue
            _, managers, _, example, _, _ = line.split("|")
            documented.update(name.strip() for name in managers.split(","))
            self.assertRegex(example.strip(), r"^`[a-z0-9-]+:[^`]+`")
        self.assertEqual(inventory.fixture_ids(inventory.ROOT)["Manager"], documented)
