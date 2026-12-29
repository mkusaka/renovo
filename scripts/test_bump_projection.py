"""Reproduce the difference between an available catalog and selected targets."""
import base64
import unittest
import npm_ranges_oracle as oracle


class BumpProjection(unittest.TestCase):
    def setUp(self):
        self.rows = oracle.cases(oracle.CASES.read_bytes())
        self.locked = [row for row in self.rows if row["locked"]]
        self.unlocked = [row for row in self.rows if not row["locked"]]

    def test_locked_rows_share_a_scoped_catalog(self):
        request = oracle.load(oracle.snapshot(self.locked, "bump"))
        lock = oracle.load(request["files"]["package-lock.json"])
        self.assertEqual(lock["packages"][""], oracle.load(request["files"]["package.json"]))
        self.assertEqual(len(lock["packages"]), 4)
        for row in self.locked:
            name, version = row["name"], row["locked"]
            node = lock["packages"]["node_modules/" + name]
            self.assertEqual(node["version"], version)
            self.assertEqual(node["resolved"], f"https://registry.npmjs.org/{name}/-/{name}-{version}.tgz")
            self.assertEqual(node.get("dev", False), row["section"] == "devDependencies")
            self.assertTrue(node["integrity"].startswith("sha512-"))
            self.assertEqual(len(base64.b64decode(node["integrity"][7:], validate=True)), 64)

    def test_unavailable_locked_release_fails_before_planning(self):
        with self.assertRaises(ValueError):
            oracle.snapshot([{**self.locked[0], "locked": "9.9.9"}], "bump")

    def test_no_inherited_catalog(self):
        request = oracle.load(oracle.snapshot(self.unlocked, "bump"))
        self.assertEqual(list(request["files"]), ["package.json"])
        with self.assertRaises(ValueError):
            oracle.snapshot(self.rows, "bump")

    def test_default_auto_replace_controls_unchanged(self):
        for mode in ("default", "auto", "replace"):
            self.assertEqual(list(oracle.load(oracle.snapshot(self.rows, mode))["files"]), ["package.json"])


if __name__ == "__main__":
    unittest.main()
