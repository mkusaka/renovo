import json
from pathlib import Path
import unittest
from unittest.mock import patch

import public_pnpm_age_guards as oracle


class PublicPnpmAgeGuards(unittest.TestCase):
    def setUp(self):
        self.binary = Path("/renovo")
        self.case = oracle.CASES["pi-speed-mode"]
        self.files = {"package.json": "manifest", "pnpm-lock.yaml": "lock"}
        self.labels = [None, "recent", None, "aged"]

    def plan(self, label, prefix=""):
        name, _, floor, _, target = self.case
        groups = []
        if label is not None:
            manifest = prefix + "package.json"
            update = dict(dep=dict(manager="npm", datasource="npm", name=name,
                                   current="^" + floor, file=manifest),
                          next="^" + target)
            groups.append(dict(name=label, checked_files=[manifest],
                               jobs=[dict(manager="npm", workspace=prefix.rstrip("/") or ".",
                                          updates=[update])]))
        return dict(schema=1, warnings=[], groups=groups)

    @patch("public_pnpm_age_guards.call")
    def test_compare_varies_each_age_independently_and_keeps_the_floor_metadata(self, call):
        call.side_effect = [self.plan(label) for label in self.labels]
        oracle.compare(self.binary, self.files, self.case, self.labels)
        name, _, floor, locked, target = self.case
        key = "npm:" + name
        for attempt, (current, candidate) in zip(call.call_args_list, oracle.AGES, strict=True):
            binary, command, request = attempt.args
            self.assertEqual((binary, command), (self.binary, ["plan"]))
            self.assertEqual(request["files"], self.files)
            self.assertEqual(request["releases"], {key: [target]})
            self.assertEqual(request["time"]["published"][key], {
                floor: oracle.NOW - 200000, locked: oracle.NOW - current,
                target: oracle.NOW - candidate,
            })
            policy = json.loads(request["config"])
            self.assertEqual(policy["minimumReleaseAge"], "1 day")
            self.assertIsNone(policy["minimumReleaseAgeBuffer"])
            self.assertEqual(policy["packageRules"][-1]["matchCurrentAge"], ">= 2 days")

    @patch("public_pnpm_age_guards.call")
    def test_compare_rejects_a_candidate_emitted_before_the_candidate_cutoff(self, call):
        call.return_value = self.plan("recent")
        with self.assertRaises(ValueError):
            oracle.compare(self.binary, self.files, self.case, self.labels)
        call.assert_called_once()

    @patch("public_pnpm_age_guards.call")
    def test_relocated_control_keeps_the_manifest_and_lock_paths_paired(self, call):
        prefix = "tools/pi-speed-mode/"
        files = {prefix + name: body for name, body in self.files.items()}
        call.side_effect = [self.plan(label, prefix) for label in self.labels]
        oracle.compare(self.binary, files, self.case, self.labels, prefix=prefix)
        for attempt in call.call_args_list:
            self.assertEqual(attempt.args[2]["files"], files)
