"""Frozen source receipt roster; no actual package manager invocation."""
import json
from pathlib import Path
import unittest

from bun_leaf_runtime import review_requests, lock_document, VERSIONS, REGISTRY


class BunPrivateLeafSource(unittest.TestCase):
    def test_actual_source_archive_and_raw_uri_roster(self):
        support=Path(__file__).resolve().parent.parent/"tests/support"
        captured=json.loads((support/"bun_1_5_0_private_leaf.json").read_bytes())
        reviewed=json.loads((support/"bun_1_5_0_private_review.json").read_bytes())
        self.assertEqual(review_requests(captured),reviewed)
        self.assertEqual(captured["native"]["status"],1)
        for mode in ("paired","maintenance"):
            source=captured[mode]
            self.assertEqual(source["lock_versions"],[2,2])
            self.assertEqual(source["config_versions"],[1,1])
            self.assertTrue(source["frozen_repeat"])
            for raw in (source["before"],source["after"]):
                doc=lock_document(raw)
                self.assertEqual(set(doc["packages"]),set(VERSIONS))
                self.assertTrue(all(row[1].startswith(REGISTRY) for row in doc["packages"].values()))
        self.assertEqual(captured["paired"]["stale_frozen_status"],1)
        self.assertNotIn("package.json",reviewed["maintenance"]["expected"])


if __name__=="__main__":
    unittest.main()
