"""Check how the digest oracle constructs the slug override cases."""
import hashlib
import json
import unittest

from digest_oracle import cases, slug_overrides


class DigestSlugOverrides(unittest.TestCase):
    def test_applies_the_slug_only_to_the_repository_for_both_update_kinds(self):
        rows = cases()
        pin, refresh = rows[2], rows[6]
        self.assertEqual(pin["current"], pin["tag"])
        self.assertNotEqual(refresh["current"], refresh["tag"])
        pin_override, refresh_override = slug_overrides(pin, refresh)
        for row, override, repository in (
            (pin, pin_override, "example/widget2"),
            (refresh, refresh_override, "example/widget6"),
        ):
            with self.subTest(action=row["action"]):
                original = json.loads(row["config"])
                self.assertNotIn("extends", original)
                policy = json.loads(override["config"])
                self.assertEqual(policy.pop("extends"), ["group:allDigest"])
                self.assertEqual(policy.pop("packageRules"), [{
                    "matchPackageNames": [repository],
                    "groupSlug": "reviewed-digests",
                }])
                original.pop("packageRules")
                self.assertEqual(policy, original)
                self.assertEqual(dict(override, config=row["config"]), row)
                self.assertEqual(
                    hashlib.sha256(override["workflow"].encode()).hexdigest(),
                    override["source_sha256"],
                )

    def test_matches_repository_when_the_action_uses_a_different_subpath(self):
        pin, refresh = (cases()[i] for i in (2, 6))
        for row in (pin, refresh):
            row["action"] = "example/widget/install-extra/step"
        for override in slug_overrides(pin, refresh):
            [rule] = json.loads(override["config"])["packageRules"]
            self.assertEqual(rule["matchPackageNames"], ["example/widget"])


if __name__ == "__main__":
    unittest.main()
