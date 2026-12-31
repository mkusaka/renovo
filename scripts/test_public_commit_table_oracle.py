"""Ensure the commit-table comparison cannot substitute declarations or flags."""
import json
import subprocess
import unittest
from unittest.mock import patch

import public_commit_table_oracle as oracle


def sample():
    original=dict(extends=["config:best-practices"],groupName="sample",groupSingleUpdates=True,commitBodyTable=True)
    profile=dict(project="order",group="sample",raw=json.dumps(original),rows=2,
                 manifest=json.dumps({"dependencies":{"tool-a":"1.0.0","tool-b":"1.0.0"}}),
                 proposals={"tool-a":["1.0.0","1.0.0","1.0.1"],"tool-b":["1.0.0","1.0.0","1.0.1"]})
    members=[dict(dep_name=name,package=name,current="1.0.0",next="1.0.1",
                  display=True,**{"from":"1.0.0","to":"1.0.1"}) for name in profile["proposals"]]
    table="| datasource | package | from  | to    |\n| ---------- | ------- | ----- | ----- |\n| npm        | tool-a  | 1.0.0 | 1.0.1 |\n| npm        | tool-b  | 1.0.0 | 1.0.1 |\n"
    return profile,dict(original=original,group="sample",table=table,members=members)


class CommitTableOracle(unittest.TestCase):
    def test_reference_has_exact_local_and_registry_identity(self):
        profile,row=sample()
        group,observed=oracle.validate(profile,row)
        self.assertEqual(len(group["updates"]),2)
        self.assertEqual(len(observed),2)
        first,second=row["members"]
        for bad in [dict(row,group="another"),dict(row,members=[first,first]),
                    dict(row,members=[dict(first,package="other"),second]),
                    dict(row,members=[dict(first,display=False),second]),
                    dict(row,members=[dict(first,**{"from":"1.0.1"}),second]),
                    dict(row,table=None)]:
            with self.assertRaises(ValueError):
                oracle.validate(profile,bad)

    @patch.object(oracle,"invoke")
    @patch.object(oracle.subprocess,"run")
    def test_native_replays_raw_canonical_and_both_member_orders(self,migrate,invoke):
        profile,row=sample()
        canonical=json.dumps(row["original"],separators=(",",":")).encode()
        migrate.return_value=subprocess.CompletedProcess(["renovo","migrate"],0,stdout=canonical,stderr=b"")
        report=dict(schema=1,full_config_supported=False,expected_base=oracle.BASE,rows=2,table=row["table"])
        invoke.side_effect=[report]*4
        self.assertEqual(oracle.compare_one("renovo",profile,row),2)
        self.assertEqual(invoke.call_count,4)
        for index,call in enumerate(invoke.call_args_list):
            self.assertEqual(call.args[1],"preview-best-practices-commit-table")
            request=call.args[2]
            source=request["profile"]
            self.assertEqual(source["base"],request["base"])
            self.assertEqual(source["config"],profile["raw"] if index<2 else canonical.decode())
            self.assertEqual(source["config_sha256"],oracle.digest(source["config"]))
            self.assertEqual(source["manifest_sha256"],oracle.digest(source["manifest"]))
            self.assertEqual(request["observed"]["base"],request["base"])
            self.assertEqual(request["observed"]["group"],request["group"]["name"])
            self.assertEqual(request["group"]["updates"][0]["dep"]["name"],"tool-a" if index%2==0 else "tool-b")
        invoke.reset_mock()
        invoke.side_effect=[dict(report,rows=1)]
        with self.assertRaises(ValueError):
            oracle.compare_one("renovo",profile,row)
        invoke.assert_called_once()


if __name__=="__main__":
    unittest.main()
