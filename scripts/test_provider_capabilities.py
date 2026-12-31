"""Protect capability-ledger coverage and fail closed on inventory changes."""
import unittest

import provider_capabilities as caps
from provider_inventory import upstream_ids, ROOT


class CapabilityLedgerTest(unittest.TestCase):
    def test_tracked_report_matches_and_each_pinned_identifier_is_present(self):
        report = caps.render()
        self.assertEqual(caps.REPORT.read_text(encoding="utf-8"), report)
        upstream = (ROOT / "docs/upstream.md").read_text(encoding="utf-8")
        sections = report.split("\n## ")
        for kind, title in (("Manager", "Manager capabilities"),
                            ("Datasource", "Datasource capabilities"),
                            ("Versioning", "Versioning capabilities"),
                            ("Platform", "Platform capabilities")):
            section, = [s for s in sections if s.startswith(title + "\n")]
            rows = [line.split(" | ")[0][2:] for line in section.splitlines()
                    if line.startswith("| ") and not line.startswith(("| ---", "| Pinned"))]
            self.assertEqual(set(rows), upstream_ids(upstream, kind))
            self.assertEqual(len(rows), len(set(rows)))
        self.assertIn("No row establishes full parity.", report)

    def test_stale_or_duplicate_policy_rejects(self):
        for value in ("allow_pairs! {\n(\"npm\", \"npm\"),\n(\"npm\", \"npm\"),\n}",
                      "allow_pairs! {\n(\"npm\",\"npm\"),\n}",
                      "allow_pairs! {\n}"):
            with self.subTest(value=value), self.assertRaises(ValueError):
                caps.closed_routes(value)

    def test_new_native_mode_requires_review(self):
        source = (ROOT / "src/planner/versioning.rs").read_text(encoding="utf-8")
        with self.assertRaises(ValueError):
            caps.version_modes(source.replace("    DockerCalendar,\n", "    DockerCalendar,\n    Unreviewed,\n"))


if __name__ == "__main__":
    unittest.main()
