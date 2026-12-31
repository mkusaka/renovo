import json
import unittest
from pathlib import Path

from conformance_routes import ROOT, ROUTES, plan, shared_module_change

FIXTURES = {"Manager": {"nuget", "npm"}, "Datasource": {"helm", "npm"}}


class ConformanceRoutes(unittest.TestCase):
    def test_known_modules_route_and_untrusted_additions_do_not_echo(self):
        original = {"lib/modules": "1", "lib/modules/manager/nuget/index.ts": "1",
                    "lib/modules/datasource/helm/index.ts": "1"}
        candidate = {"lib/modules": "2", "lib/modules/manager/nuget/index.ts": "2",
                     "lib/modules/datasource/helm/index.ts": "2",
                     "lib/modules/manager/unreviewed/index.ts": "2"}
        before = {"manager/nuget": "1", "datasource/helm": "1", "lib/modules": "1"}
        after = {"manager/nuget": "2", "datasource/helm": "2", "lib/modules": "2",
                 "manager/unreviewed": "2"}
        report = plan(before, after, original, candidate, FIXTURES)
        self.assertEqual(report["added_unreviewed"], {"manager": 1})
        self.assertNotIn("manager/unreviewed", json.dumps(report))
        self.assertEqual(report["shared"], [])
        self.assertEqual(set(report["required_routes"]), {"nuget-locks", "nuget-leaf", "nuget-candidate",
                          "manifest-matrix", "planner-rules", "cache-boundaries", "registry-matrix",
                          "scope-policy", "unclassified-module-review", "full-reference"})

    def test_shared_module_and_reference_changes_require_full_recheck(self):
        original = {"lib/modules": "1", "lib/modules/datasource/common.ts": "1",
                    "lib/modules/manager/custom/regex/index.ts": "1", "package.json": "1"}
        candidate = dict(original, **{"lib/modules": "2", "lib/modules/datasource/common.ts": "2",
                                     "lib/modules/manager/custom/regex/index.ts": "2", "package.json": "2"})
        before = {"manager/custom.regex": "1", "lib/modules": "1", "lib/config": "1"}
        after = {"manager/custom.regex": "2", "lib/modules": "2", "lib/config": "2"}
        report = plan(before, after, original, candidate, FIXTURES)
        self.assertEqual(report["shared"], ["lib/config", "lib/modules/shared"])
        self.assertEqual(report["reference_inputs"], [{"change": "modified", "input": "package.json"}])
        for name in ("reference-input-review", "full-reference", "manager:custom.regex"):
            self.assertIn(name, report["required_routes"])

    def test_unknown_or_removed_version_modes_require_review(self):
        before = {"versioning/debian": "1", "versioning/exact": "1", "platform/gitlab": "1"}
        after = {"versioning/exact": "2", "platform/gitlab": "2"}
        report = plan(before, after, {}, {}, FIXTURES)
        self.assertEqual(report["reviewed_modules"][1]["change"], "removed")
        for name in ("versioning-matrix", "versioning:exact", "unclassified-module-review",
                     "scm-projection", "lifecycle", "full-reference"):
            self.assertIn(name, report["required_routes"])

    def test_conservative_ancestor_and_no_difference(self):
        self.assertTrue(shared_module_change({"lib/modules": "1"}, {"lib/modules": "2"}, {}, {}))
        self.assertEqual(plan({}, {}, {}, {}, FIXTURES)["required_routes"], {})
        for path in ROUTES.values():
            self.assertTrue((ROOT / Path(path)).is_file(), path)
