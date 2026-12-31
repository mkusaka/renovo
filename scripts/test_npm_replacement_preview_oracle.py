"""Ensure byte manifest previews remain a separate non-executable result."""
import json
import subprocess
import unittest
from unittest.mock import patch

import npm_replacement_preview_oracle as oracle


def sample():
    case=oracle.cases()[0]
    candidate=case["manifest"].replace('"faker": "^5.0.0"','"@faker-js/faker": "^5.0.0"')
    row=dict(original=json.loads(case["raw"]),dep_name="faker",package_name="faker",current="^5.0.0",
             alias=False,replacement_name="@faker-js/faker",replacement_version="5.5.3",new_value="^5.0.0",
             range="update-lockfile",approach="replace",candidate=candidate)
    return case,row


class ReplacementPreviewOracle(unittest.TestCase):
    def test_expected_preview_does_not_authorize_artifacts_or_external_writes(self):
        case,row=sample()
        expected=oracle.expected(case,row)
        self.assertFalse(expected["executable"])
        self.assertFalse(expected["artifact_complete"])
        self.assertEqual(expected["candidate"]["manifest"],row["candidate"])
        self.assertEqual(expected["candidate"]["manifest_sha256"],oracle.digest(row["candidate"]))
        held=oracle.expected(dict(case,outcome="held_collision"),dict(row,candidate=None))
        self.assertIsNone(held["candidate"])
        self.assertTrue(held["ordinary_held"])

    @patch.object(oracle,"invoke")
    @patch.object(oracle.subprocess,"run")
    def test_exact_catalog_observation_and_raw_canonical_are_replayed(self,migrate,invoke):
        case,row=sample()
        canonical=json.dumps(row["original"],separators=(",",":")).encode()
        migrate.return_value=subprocess.CompletedProcess(["renovo","migrate"],0,stdout=canonical,stderr=b"")
        report=oracle.expected(case,row)
        invoke.side_effect=[report,report]
        self.assertEqual(oracle.compare_one("renovo",case,row,"reviewed-catalog"),2)
        for index,call in enumerate(invoke.call_args_list):
            self.assertEqual(call.args[1],"preview-best-practices-replacement-manifest")
            request=call.args[2]
            self.assertEqual(request["catalog"],"reviewed-catalog")
            self.assertEqual(request["profile"]["config"],case["raw"] if index==0 else canonical.decode())
            self.assertEqual(request["profile"]["manifest"],case["manifest"])
            self.assertEqual(request["observed"]["base"],oracle.BASE)
            self.assertEqual(request["observed"]["declarations"][0]["current_version"],"5.4.0")
            self.assertNotIn("newName",request)
        invoke.reset_mock()
        invoke.side_effect=[dict(report,artifact_complete=True)]
        with self.assertRaises(ValueError):
            oracle.compare_one("renovo",case,row,"reviewed-catalog")
        invoke.assert_called_once()


if __name__=="__main__":
    unittest.main()
