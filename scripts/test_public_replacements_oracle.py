"""Require exact catalog/candidate binding and ordered replacement evidence."""
import json
import subprocess
import unittest
from unittest.mock import patch

import public_replacements_oracle as oracle


class ReplacementOracle(unittest.TestCase):
    def test_boundary_matrix_covers_transition_values_and_exact_declared_range(self):
        self.assertTrue({"4.0.0","4.0.1","3.999.999","5.0.0","5.0.1","4.999.999"}.issubset(
            oracle.versions(">=4.0.0 <5.0.0")))
        data={"rules":[{"names":["faker"],"current":">=4.0.0 <5.0.0"},
                       {"names":["react-query/devtools"],"current":">=2.0.0"}]}
        case=oracle.matrix(data)
        declarations=json.loads(case["manifest"])["dependencies"]
        self.assertEqual(len(declarations),len(case["observations"]))
        for row in case["observations"]:
            self.assertEqual(declarations[row["dep_name"]],f'npm:{row["package_name"]}@{row["current"]}')
            self.assertNotEqual(row["package_name"],"react-query/devtools")
        self.assertTrue(any(row["package_name"]=="typeorm-seeding" and row["current"]=="^1.6.0" and
                            row["current_version"]=="1.7.0" for row in case["observations"]))

    @patch.object(oracle,"invoke")
    @patch.object(oracle.subprocess,"run")
    def test_raw_and_canonical_replay_preserve_catalog_and_observed_current(self,migrate,invoke):
        raw="{extends:['config:best-practices']}"
        original={"extends":["config:best-practices"]}
        case=dict(raw=raw,manifest="{}",observations=[dict(dep_type="dependencies",dep_name="alias",
                package_name="widget",current="^1.0.0",current_version="1.0.3")])
        replacement=dict(name="other",version=None,matched_rules=[1])
        decision=dict(status="replacement_version_unspecified",ordinary_held=True,replacement=replacement)
        row=dict(original=original,decisions=[decision])
        canonical=json.dumps(original,separators=(",",":")).encode()
        migrate.return_value=subprocess.CompletedProcess(["renovo","migrate"],0,stdout=canonical,stderr=b"")
        report=dict(schema=1,full_config_supported=False,expected_base=oracle.BASE,catalog_rules=136,
                    unmatchable_catalog_names=1,checked=1,decisions=[decision],executable=False)
        invoke.side_effect=[report,report]
        self.assertEqual(oracle.compare_one("renovo",case,row,"fixed-catalog"),(1,1))
        for index,call in enumerate(invoke.call_args_list):
            self.assertEqual(call.args[1],"inspect-best-practices-replacements")
            request=call.args[2]
            self.assertEqual(request["catalog"],"fixed-catalog")
            self.assertEqual(request["observed"],dict(base=oracle.BASE,declarations=case["observations"]))
            profile=request["profile"]
            self.assertEqual(profile["base"],oracle.BASE)
            self.assertEqual(profile["config"],raw if index==0 else canonical.decode())
            self.assertEqual(profile["config_sha256"],oracle.digest(profile["config"]))
            self.assertEqual(profile["manifest_sha256"],oracle.digest(profile["manifest"]))
        invoke.reset_mock()
        bad=dict(report,executable=True)
        invoke.side_effect=[bad]
        with self.assertRaises(ValueError):
            oracle.compare_one("renovo",case,row,"fixed-catalog")
        invoke.assert_called_once()


if __name__=="__main__":
    unittest.main()
