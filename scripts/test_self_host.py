import unittest
from self_host import inventory


class SelfHost(unittest.TestCase):
    def test_direct_dependency_version_disambiguation(self):
        manifest = {"package": {"name": "app"},
                    "dependencies": {"local": {"path": ".."},
                                     "alias": {"package": "example", "version": "1"}}}
        app = {"name": "app", "dependencies": ["local", "example 1.1.0"]}
        source = "registry+https://github.com/rust-lang/crates.io-index"
        lock = {"package": [app, {"name": "example", "version": "1.1.0", "source": source},
                            {"name": "example", "version": "2.0.0", "source": source}]}
        self.assertEqual(inventory(manifest, lock), {"example": ("1", "1.1.0")})
        app["dependencies"] = ["local", "example"]
        with self.assertRaises(ValueError):
            inventory(manifest, lock)
