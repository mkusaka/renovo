"""Check that the pnpm age comparison preserves groups and shared-lock holds."""
from copy import deepcopy
import json
import unittest
from unittest.mock import patch

from pnpm_age_oracle import NOW, RULES, compare_plans, fixture, run


class PnpmAgeOracle(unittest.TestCase):
    def setUp(self):
        self.binary = "renovo"
        self.files = fixture()
        groups = {"apps/api/package.json": "aged", "apps/web/package.json": "recent"}
        self.observations = [{
            "published": {"1.0.1": NOW - 86399, "1.1.0": NOW - 86400},
            "groups": groups,
        }]
        self.report = dict(schema=1, dependencies=2, warnings=[], groups=[], workspaces=[
            dict(manager="pnpm", root=".", manifest="pnpm-workspace.yaml", lockfile="pnpm-lock.yaml",
                 members=sorted(groups),
                 shared_lock=dict(affected_groups={label: [path] for path, label in groups.items()},
                                  blockers=["shared_resolution_disabled"], conflicts=[])),
        ])
        for path, label in groups.items():
            dependency = dict(manager="npm", datasource="npm", name="demo",
                              current="^1.0.0", file=path)
            self.report["groups"].append(dict(
                name=label, checked_files=[path],
                jobs=[dict(manager="npm", workspace=path.rpartition("/")[0],
                           updates=[dict(dep=dependency, next="^1.2.0")])],
            ))

    def test_matches_groups_and_keeps_shared_lock_held(self):
        with patch("pnpm_age_oracle.call", return_value=self.report) as invoke:
            self.assertEqual(compare_plans(self.binary, self.files, self.observations), 2)
        invoke.assert_called_once()
        binary, command, snapshot = invoke.call_args.args
        self.assertEqual((binary, command), (self.binary, ["plan"]))
        self.assertEqual(snapshot["files"], self.files)
        self.assertEqual(snapshot["releases"], {"npm:demo": ["1.2.0"]})
        self.assertEqual(snapshot["time"], {"now": NOW, "published": {
            "npm:demo": self.observations[0]["published"],
        }})
        self.assertEqual(json.loads(snapshot["config"]), {
            "rangeStrategy": "bump", "groupName": "recent", "packageRules": RULES,
        })

    def test_local_workspace_links_do_not_request_registry_updates(self):
        with patch("pnpm_age_oracle.capture", return_value=self.observations) as capture, \
                patch("pnpm_age_oracle.call", return_value=self.report) as invoke:
            self.assertEqual(run("root", self.binary), 8)
        self.assertEqual(capture.call_count, 4)
        baseline, *variants = [args.args[2] for args in invoke.call_args_list]
        self.assertNotIn("npm:web", baseline["releases"])
        self.assertNotIn("workspace:*", baseline["files"]["pnpm-lock.yaml"])
        for linked, args, shorthand in zip(variants, capture.call_args_list[1:],
                                            ("workspace:*", "workspace:^", "workspace:~"), strict=True):
            self.assertEqual(args.kwargs, {"linked": shorthand})
            self.assertEqual(linked["releases"]["npm:web"], ["9.0.0"])
            self.assertIn("version: link:../web", linked["files"]["pnpm-lock.yaml"])
            self.assertIn("specifier: " + shorthand, linked["files"]["pnpm-lock.yaml"])
            self.assertEqual(json.loads(linked["files"]["apps/api/package.json"])["devDependencies"]["web"],
                             shorthand)
        with patch("pnpm_age_oracle.call", return_value=dict(self.report, dependencies=3)), \
                self.assertRaises(ValueError):
            compare_plans(self.binary, linked["files"], self.observations, linked=True)

    def test_rejects_swapped_members_even_if_the_lock_groups_are_also_swapped(self):
        changed = deepcopy(self.report)
        first, second = changed["groups"]
        first["name"], second["name"] = second["name"], first["name"]
        shared = changed["workspaces"][0]["shared_lock"]
        shared["affected_groups"] = {row["name"]: row["checked_files"] for row in changed["groups"]}
        with patch("pnpm_age_oracle.call", return_value=changed), self.assertRaises(ValueError):
            compare_plans(self.binary, self.files, self.observations)

    def test_rejects_a_lost_lock_hold_or_warnings(self):
        for failure in ("hold", "warning", "checked files"):
            with self.subTest(failure=failure):
                changed = deepcopy(self.report)
                if failure == "hold":
                    changed["workspaces"][0]["shared_lock"]["blockers"].clear()
                elif failure == "warning":
                    changed["warnings"].append("unexpected planner warning")
                else:
                    changed["groups"][0]["checked_files"].clear()
                with patch("pnpm_age_oracle.call", return_value=changed), self.assertRaises(ValueError):
                    compare_plans(self.binary, self.files, self.observations)


if __name__ == "__main__":
    unittest.main()
