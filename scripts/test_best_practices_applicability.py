"""The fixed source audit is evidence and has no network/plan authority."""
import unittest

from best_practices_applicability import effect_classes, source_records
from capture_public_npm_current_sources import safe_field


class BestPracticesApplicabilityTests(unittest.TestCase):
    def test_any_unmodeled_effect_remains_visible(self):
        report = effect_classes(["groupName", "abandonmentThreshold", "semanticCommitType", "futureEffect"])
        self.assertEqual(report["bounded_candidate_components"], ["groupName"])
        self.assertEqual(report["separate_or_readonly_components"], ["abandonmentThreshold"])
        self.assertEqual(report["unmodeled_effect_keys"], ["futureEffect", "semanticCommitType"])

    def test_exact_public_version_source_fixture_is_bound(self):
        rows = source_records()
        self.assertEqual(len(rows), 20)
        self.assertEqual(len({(row["name"], row["version"]) for row in rows}), 20)
        self.assertTrue(all(row["status"] == "observed" and row["http_status"] == 200 for row in rows))
        self.assertIn(("@types/node", "26.6.12"), {(row["name"], row["version"]) for row in rows})

    def test_capture_source_fields_do_not_preserve_credentials_or_unknown_fields(self):
        self.assertTrue(safe_field({"url": "git+https://github.com/org/example.git", "type": "git"}))
        self.assertTrue(safe_field("https://github.com/org/example#readme"))
        self.assertFalse(safe_field("https://a:secret@example.invalid/path"))
        self.assertFalse(safe_field("https://example.invalid/path?token=secret"))
        self.assertFalse(safe_field({"url": "https://example.invalid", "token": "secret"}))


if __name__ == "__main__":
    unittest.main()
