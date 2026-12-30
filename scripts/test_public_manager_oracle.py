"""Exercise mixed manager replay assertions without a checkout or registry."""
import json
import unittest

from public_manager_oracle import MANIFEST, PINS, WORKFLOW, mixed_group


class MixedGroup(unittest.TestCase):
    def replay(self, fault=None):
        manifest = json.dumps(dict(devDependencies=PINS, unrelated="untouched"))
        reference = [[name, "npm", version] for name, version in PINS.items()]
        held = []

        def run(command, *args, data):
            snapshot = json.loads(data)
            files = snapshot["files"]
            policy = json.loads(snapshot["config"])
            self.assertEqual(policy["enabledManagers"], ["custom.regex", "custom.jsonata"])
            if command == "extract":
                return [dict(manager="custom.jsonata", name=name, datasource=source,
                             current=version) for name, source, version in reference]
            if command == "patch":
                self.assertEqual(args, ("tooling",))
                raw = json.loads(files[MANIFEST])
                raw["devDependencies"] = {"oxfmt": "0.81.1", "oxlint": "1.96.1"}
                if fault == "edit":
                    del raw["unrelated"]
                return {MANIFEST: json.dumps(raw), WORKFLOW: files[WORKFLOW].replace("1.2.3", "1.2.4")}
            self.assertEqual(command, "plan")
            if files[MANIFEST] != manifest:
                return dict(warnings=[], groups=[{}] if fault == "followup" else [])
            if len(snapshot["releases"]) < 3:
                held.append(set(snapshot["releases"]))
                return dict(warnings=["missing"], groups=[{}] if fault == "partial" else [])
            jobs = [dict(manager="custom.jsonata", workspace=".", updates=[{}, {}]),
                    dict(manager="custom.regex", workspace=".github/workflows", updates=[{}])]
            if fault == "combined":
                jobs.pop()
            return dict(warnings=[], groups=[dict(name="tooling", checked_files=list(files), jobs=jobs)])

        mixed_group(run, [{"customType": "regex"}], reference, manifest)
        self.assertEqual(len(held), 3)
        self.assertEqual(len(set(map(frozenset, held))), 3)

    def test_checks_all_release_pages(self):
        self.replay()

    def test_rejects_incomplete_or_unrelated_changes(self):
        for fault in ("combined", "partial", "edit", "followup"):
            with self.subTest(fault=fault), self.assertRaises(ValueError):
                self.replay(fault)
