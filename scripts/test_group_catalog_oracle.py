import json
import unittest

from group_catalog_oracle import HELD, NAMES, PACKAGES, assignments, snapshot


class GroupCatalog(unittest.TestCase):
    def test_explicit_catalog_and_complete_null_source_evidence(self):
        self.assertEqual(len(set(NAMES)), 83)
        self.assertEqual(len(NAMES), 83)
        self.assertEqual(set(NAMES) & HELD, {"gradle", "nodeJs", "recommended"})
        for name in NAMES:
            data = snapshot(name)
            self.assertEqual(json.loads(data["config"]), {"extends": ["group:" + name]})
            self.assertEqual(len(data["sources"]), 27)
            self.assertEqual(data["sources"], dict.fromkeys(data["releases"]))

    def test_exact_manifest_partition(self):
        path = "package.json"
        updates = [dict(dep=dict(file=path, name=name, current="1.0.0", manager="npm", datasource="npm"),
                        next="1.1.0") for name in PACKAGES]

        def report(rows):
            group = dict(name="team", checked_files=[path],
                         jobs=[dict(manager="npm", workspace=".", updates=rows)])
            return dict(schema=1, groups=[group], dependencies=len(PACKAGES), warnings=[])

        self.assertEqual(assignments(report(updates)), dict.fromkeys(PACKAGES, "team"))
        for rows in [updates[:-1], updates + updates[:1], [dict(updates[0], next="2.0.0"), *updates[1:]]]:
            with self.assertRaises(ValueError):
                assignments(report(rows))
        bad = report(updates)
        bad["groups"][0]["checked_files"] = []
        with self.assertRaises(ValueError):
            assignments(bad)
