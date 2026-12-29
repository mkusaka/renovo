from copy import deepcopy
import unittest

from peer_matrix import release
from public_shadow import CURRENT, inspect, request


class Exchange(unittest.TestCase):
    def test_schema_id_and_versions(self):
        reply = dict(schema=1, id=3, result={"Ok": dict(op="releases", versions=["v1.4.5"])})
        self.assertEqual(release(reply, "npm", 3), "v1.4.5")
        for bad in [dict(reply, schema=2), dict(reply, id=1), dict(reply, extra=1)]:
            with self.assertRaises(ValueError):
                release(bad, "npm", 3)
        with self.assertRaises(ValueError):
            release(reply, "github-digest", 3)

    def test_live_input_is_a_projection(self):
        data = request()
        self.assertEqual(data["snapshot"]["releases"], {})
        self.assertEqual(set(data["snapshot"]["files"]), {"package.json"})
        self.assertEqual({p["package"] for p in data["permits"]}, set(CURRENT))

    def test_group_integrity(self):
        updates = [dict(dep=dict(name=key, current=value, manager="npm", datasource="npm",
                                file="package.json"), next="^8.1.0") for key, value in CURRENT.items()]
        job = dict(manager="npm", workspace=".", updates=updates)
        group = dict(name="runtime (major)", checked_files=["package.json"], jobs=[job])
        plan = dict(dependencies=2, warnings=[], groups=[group])
        self.assertEqual(inspect(plan), dict(jobs=1, groups=1, packages=2))
        for bad in (dict(plan, warnings=["held"]), dict(plan, groups=[]),
                    dict(plan, groups=[group, group]), dict(plan, dependencies=1)):
            with self.assertRaises(ValueError):
                inspect(bad)
        for key, value in [("manager", "bundler"), ("workspace", "nested"), ("updates", [])]:
            bad = deepcopy(plan)
            bad["groups"][0]["jobs"][0][key] = value
            with self.assertRaises(ValueError):
                inspect(bad)
