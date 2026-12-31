"""Ensure group-policy comparison preserves the exact update membership."""
import json
import subprocess
import unittest
from unittest.mock import patch

import group_merge_oracle as oracle


def branch(profile):
    root = profile["config"]
    members = []
    for name in sorted(profile["names"]):
        flags = dict(automerge=root["automerge"],
                     platform_automerge=root["platformAutomerge"], automerge_type="pr")
        for rule in root.get("packageRules", []):
            if name not in rule["matchPackageNames"]:
                continue
            for upstream,local in [("automerge","automerge"),("platformAutomerge","platform_automerge"),
                                   ("automergeType","automerge_type")]:
                if upstream in rule:
                    flags[local] = rule[upstream]
        members.append(dict(name=name,**flags))
    return dict(automerge=all(member["automerge"] for member in members),
                platform_automerge=members[0]["platform_automerge"],
                automerge_type=members[0]["automerge_type"],members=members,maintenance=1)


class GroupMergeOracle(unittest.TestCase):
    def setUp(self):
        self.profile=oracle.profiles()[0]
        self.branch=branch(self.profile)

    def test_independent_reference_rejects_wrong_group_merge_semantics(self):
        for changed in (dict(self.branch,automerge=False),
                        dict(self.branch,platform_automerge=True),
                        dict(self.branch,automerge_type="branch"),
                        dict(self.branch,members=self.branch["members"][::-1]),
                        dict(self.branch,maintenance=0)):
            with self.assertRaises(ValueError):
                oracle.expected(self.profile,changed)

    @patch.object(oracle,"invoke")
    def test_native_members_are_bound_to_the_exact_lifecycle_group(self,invoke):
        facts={m["name"]:m for m in self.branch["members"]}
        decisions=[{key:value for key,value in facts[name].items() if key!="name"}
                   for name in self.profile["names"]]
        report=dict(expected_base=oracle.BASE,dashboard_update=None,decisions=[
            dict(group="sample",number=7,expected_head=oracle.HEAD,action="automerge",
                 merge_intent=dict(status="requested",mode="renovo_managed_pr"))])
        invoke.side_effect=[dict(full_config_supported=False,decisions=decisions),report]
        self.assertEqual(oracle.compare_one("renovo",self.profile,self.branch),"requested")
        candidate,lifecycle=invoke.call_args_list
        self.assertEqual(candidate.args[1],"inspect-best-practices-candidates")
        self.assertEqual(lifecycle.args[1],"lifecycle")
        snapshot=lifecycle.args[2]
        self.assertEqual(snapshot["group_merge_intents"][0]["base"],oracle.BASE)
        self.assertEqual(snapshot["group_merge_intents"][0]["group"],snapshot["desired"][0]["name"])
        for member,update in zip(snapshot["group_merge_intents"][0]["members"],
                                 snapshot["open"][0]["group"]["updates"],strict=True):
            self.assertEqual({key:member[key] for key in update["dep"]},update["dep"])
            self.assertEqual(member["next"],update["next"])
            self.assertTrue(member["automerge"])

        invoke.side_effect=[dict(full_config_supported=False,decisions=decisions),
                            dict(report,decisions=[dict(report["decisions"][0],action="unchanged")])]
        with self.assertRaises(ValueError):
            oracle.compare_one("renovo",self.profile,self.branch)

        incorrect=[dict(decisions[0],automerge=False),*decisions[1:]]
        invoke.reset_mock()
        invoke.side_effect=[dict(full_config_supported=False,decisions=incorrect)]
        with self.assertRaises(ValueError):
            oracle.compare_one("renovo",self.profile,self.branch)
        invoke.assert_called_once()

    def test_safe_holds_are_distinct_from_reference_all_members_opt_out(self):
        for profile in oracle.profiles():
            observed=oracle.expected(profile,branch(profile))
            if profile["id"]=="member_opt_out":
                self.assertEqual(observed,dict(status="member_opt_out",mode=None))
            elif profile["id"].startswith("mixed"):
                self.assertEqual(observed,dict(status="unsupported_mode",mode=None))
            elif profile["id"]=="trusted_disabled":
                self.assertEqual(observed["status"],"disabled_by_trusted_policy")
            else:
                self.assertEqual(observed["status"],"requested")
