import unittest

from conan_identity_reference import DEFAULT, PRIVATE, expected, queries


class ConanIdentityReference(unittest.TestCase):
    def test_reference_expectations_distinguish_channels_versions_and_routes(self):
        report=expected()
        rows={row["name"]:row for row in report["rows"]}
        self.assertEqual(len(report["extracted"]),7)
        self.assertEqual(len(rows),13)
        self.assertEqual(len(queries()),13)
        self.assertEqual(report["defaults"],[DEFAULT])
        self.assertEqual(rows["default-named-channel"]["http"],[])
        self.assertIsNone(rows["default-named-channel"]["result"])
        self.assertEqual(rows["private-default"]["result"],rows["private-default-other-current"]["result"])
        self.assertNotEqual(rows["private-default"]["cache"],rows["private-default-other-current"]["cache"])
        self.assertEqual(rows["private-stable"]["result"]["releases"],[{"version":"8.0.0"},{"version":"99.0.0"}])
        self.assertEqual(rows["digest-channel"]["http"][0]["url"],PRIVATE+"v2/conans/widget/8.0.0/alice/stable/revisions")
        self.assertEqual(rows["digest-default"]["http"],rows["digest-other-current"]["http"])
        self.assertNotEqual(rows["digest-default"]["cache"],rows["digest-other-current"]["cache"])
        self.assertEqual(rows["digest-missing-new-value"]["http"],[])
        self.assertIsNone(rows["digest-empty"]["result"])


if __name__=="__main__":
    unittest.main()
