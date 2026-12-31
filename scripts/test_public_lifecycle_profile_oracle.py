"""Regression tests for public lifecycle-profile evidence selection."""
import json
import subprocess
import unittest
from unittest.mock import patch

import public_lifecycle_profile_oracle as oracle


def fixtures(project):
    fixture = oracle.FIXTURES[project]
    automerge, platform = fixture["expected"]
    raw = "{extends:['config:best-practices']}"
    case = dict(project=project, raw=raw, manifest="{}", group=fixture["group"],
                proposals=fixture["proposals"])
    members = []
    for name, (current, target) in fixture["proposals"].items():
        prefix = current[0] if current.startswith(("~", "^")) else ""
        members.append(dict(name=name, current=current, next=prefix + target, automerge=automerge,
                            platform_automerge=platform, automerge_type="pr"))
    row = dict(original={"extends": ["config:best-practices"]}, group=fixture["group"],
               automerge=automerge, platform_automerge=platform, automerge_type="pr", members=members)
    return case, row


class PublicLifecycleProfileTest(unittest.TestCase):
    def test_reference_must_bind_each_member_and_exact_values(self):
        for project in oracle.FIXTURES:
            case, row = fixtures(project)
            group = oracle.validate(case, row)
            self.assertEqual(len(group["updates"]), 2)
            first, second = row["members"]
            for bad in [
                dict(row, group="some-other-group"), dict(row, automerge=not row["automerge"]),
                dict(row, automerge_type="branch"), dict(row, members=[first,first]),
                dict(row, members=[dict(first, next="9.9.9"),second]),
                dict(row, members=[dict(first, current="0.0.0"),second]),
                dict(row, members=[dict(first, platform_automerge=not first["platform_automerge"]),second]),
            ]:
                with self.assertRaises(ValueError):
                    oracle.validate(case,bad)

    @patch.object(oracle,"invoke")
    @patch.object(oracle.subprocess,"run")
    def test_raw_and_canonical_are_compared_with_both_trust_values(self,migrate,invoke):
        case,row=fixtures(oracle.PI)
        group=oracle.validate(case,row)
        canonical=json.dumps(row["original"],separators=(",",":")).encode()
        migrate.return_value=subprocess.CompletedProcess(["renovo","migrate"],0,stdout=canonical,stderr=b"")
        invoke.side_effect=[oracle.expected_report(case,group,trusted) for _ in range(2) for trusted in (True,False)]
        self.assertEqual(oracle.compare_one("renovo",case,row),2)
        self.assertEqual(invoke.call_count,4)
        for index,call in enumerate(invoke.call_args_list):
            self.assertEqual(call.args[1],"lifecycle")
            snapshot=call.args[2]
            profile=snapshot["repository_merge_profile"]
            self.assertEqual(profile["base"],snapshot["base"])
            self.assertEqual(profile["config"],case["raw"] if index<2 else canonical.decode())
            self.assertEqual(profile["config_sha256"],oracle.digest(profile["config"]))
            self.assertEqual(profile["manifest_sha256"],oracle.digest(profile["manifest"]))
            self.assertEqual(snapshot["policy"]["automerge"],index%2==0)
            self.assertEqual(snapshot["open"][0]["group"],snapshot["desired"][0])
            self.assertNotIn("group_merge_intents",snapshot)
        invoke.reset_mock()
        invoke.side_effect=[oracle.expected_report(case,group,False)]
        with self.assertRaises(ValueError):
            oracle.compare_one("renovo",case,row)
        invoke.assert_called_once()

    def test_repository_opt_out_is_not_rewritten_as_trusted_opt_out(self):
        for project in oracle.FIXTURES:
            case,row=fixtures(project)
            group=oracle.validate(case,row)
            enabled=oracle.expected_report(case,group,True)["decisions"][0]
            disabled=oracle.expected_report(case,group,False)["decisions"][0]
            if project==oracle.ESLINT:
                self.assertEqual(enabled,disabled)
                self.assertEqual(enabled["merge_intent"],dict(status="member_opt_out",mode=None))
            else:
                self.assertEqual(enabled["action"],"automerge")
                self.assertEqual(disabled["action"],"unchanged")
                self.assertEqual(disabled["merge_intent"]["status"],"disabled_by_trusted_policy")


if __name__=="__main__":
    unittest.main()
