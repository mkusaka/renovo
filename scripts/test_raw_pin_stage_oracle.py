"""The raw stage driver cannot silently equate installed, lookup and target."""
import unittest
from raw_pin_stage_oracle import request_for
from best_practices_composite_oracle import digest, PI


class RawStageRequest(unittest.TestCase):
    def test_request_binds_actual_locked_not_raw_source_pin(self):
        files={"renovate.json5":"{}","package.json":"{}","pnpm-lock.yaml":"lock"}
        project=dict(project=PI,files=files,lock_path="pnpm-lock.yaml",rulesText="[]",rows=[{
            "name":"@types/node","declared":"^26.6.11","locked":"26.6.12","source_url":"https://github.com/DefinitelyTyped/DefinitelyTyped",
            "rows":[dict(scenario="only",lookup_current="26.6.11",finite_releases=[dict(version="26.6.11",published=None)])]}])
        request,source=request_for(project,"only","{}")
        self.assertEqual(request["observed"]["declarations"][0]["current_version"],"26.6.12")
        self.assertEqual(source["@types/node"][1]["lookup_current"],"26.6.11")
        self.assertEqual(request["profile"]["basis"]["rules_sha256"],digest("[]"))
        self.assertNotIn("trusted",request)
        request["observed"]["basis"]["base"]="b"*40
        self.assertNotEqual(request["observed"]["basis"],request["profile"]["basis"])


if __name__=="__main__":unittest.main()
