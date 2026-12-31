"""Review identity input controls preserve exact basis and synthetic separation."""
import unittest
from best_practices_composite_oracle import ESLINT, PROFILES, digest, synthetic_branch_request


class BranchIdentityRequest(unittest.TestCase):
    def test_synthetic_collision_uses_distinct_declarations_and_exact_basis(self):
        profile=PROFILES[ESLINT]
        files={"renovate.json5":"{extends:['config:best-practices']}","package.json":"{}","yarn.lock":"original"}
        result={"rulesText":"[]","rulesDigest":digest("[]")}
        case={"declarations":[]}
        request=synthetic_branch_request(profile,files,result,case,"{}",["@scope/foo","scope-foo"])
        self.assertEqual(request["scope"],"ordinary_major")
        self.assertEqual([obs["dep_name"] for obs in request["observed"]["declarations"]],["@scope/foo","scope-foo"])
        self.assertIn('"@scope/foo@1.0.0":',request["profile"]["lock"])
        self.assertIn('scope-foo@1.0.0:',request["profile"]["lock"])
        for section in ("profile","observed","trusted"):
            self.assertEqual(request[section]["basis"]["manifest_sha256"],digest(request["profile"]["manifest"]))
            self.assertEqual(request[section]["basis"]["lock_sha256"],digest(request["profile"]["lock"]))
        self.assertEqual(request["profile"]["basis"]["config_sha256"],digest(files["renovate.json5"]))
        self.assertEqual(request["profile"]["basis"]["rules_sha256"],result["rulesDigest"])


if __name__=="__main__":unittest.main()
