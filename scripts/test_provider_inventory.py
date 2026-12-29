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
