"""Reference driver must preserve distinct basis bindings and source provenance."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import best_practices_composite_oracle as oracle


class CompositeReference(unittest.TestCase):
    def test_distinct_basis_records_cannot_share_mutation(self):
        profile=oracle.PROFILES[oracle.ESLINT]
        files={"renovate.json5":"{}","package.json":"{}",profile["lock"]:"lock"}
        request=oracle.request_for(profile,files,{"rulesText":"[]","rulesDigest":oracle.digest("[]")},
                                   {"declarations":[]},"{}")
        original=request["profile"]["basis"]["base"]
        request["observed"]["basis"]["base"]="b"*40
        self.assertEqual(request["profile"]["basis"]["base"],original)
        self.assertEqual(request["trusted"]["basis"]["base"],original)
        self.assertNotEqual(request["observed"]["basis"],request["profile"]["basis"])

    @patch.object(oracle,"verify")
    @patch.object(oracle.subprocess,"run")
    def test_source_metadata_tamper_rejected_before_any_reference_execution(self,run,verify):
        with tempfile.TemporaryDirectory() as directory:
            source=Path(directory)/"tampered.json"
            source.write_text('{"rows":[]}')
            with self.assertRaises(ValueError):oracle.capture("root","corpus",source)
            verify.assert_called_once_with("root")
            run.assert_not_called()


if __name__=="__main__":
    unittest.main()
