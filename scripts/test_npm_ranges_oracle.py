"""Offline invariants for the pinned npm range-strategy comparison."""
import unittest

import npm_ranges_oracle as oracle


class NpmRanges(unittest.TestCase):
    def setUp(self):
        self.data = oracle.CASES.read_bytes()
        self.report = oracle.load(oracle.REFERENCE.read_bytes())
        self.results = self.report["results"]

    def test_auto_defaults_and_peer_exception(self):
        rows = oracle.validate(self.data, self.report)
        self.assertEqual(len(rows), 13)
        self.assertEqual(self.results["peer"]["auto"]["strategy"], "widen")
        self.assertEqual(self.results["peer"]["auto"]["updates"][0]["requirement"], "^1.2.3 || ^2.0.0")
        self.assertEqual(self.results["locked-floor"]["default"]["current"], "1.4.2")
        self.assertEqual(self.results["locked-floor"]["default"]["updates"], [])

    def test_lock_only_is_not_a_manifest_change(self):
        changes = oracle.manifest_updates(self.results, "auto")
        self.assertNotIn("new-lock", changes)
        self.assertNotIn("tilde-lock", changes)
        self.assertNotIn("in-range", changes)
        self.assertTrue(self.results["new-lock"]["auto"]["updates"][0]["lockOnly"])
        self.assertEqual(changes["out-of-range"], "^2.0.0")
        self.assertEqual(changes["tilde-out"], "~1.3.0")

    def test_bump_uses_lowest_available_matching_release(self):
        values = oracle.manifest_updates(self.results, "bump")
        self.assertNotIn("locked-floor", values)
        self.assertEqual(values["in-range"], "^1.4.2")
        self.assertEqual(values["tilde-zero"], "~0.0.2")
        self.assertEqual(self.results["in-range"]["replace"]["current"], "1.4.2")
        self.assertEqual(self.results["in-range"]["bump"]["current"], "1.2.3")

    def test_unreviewed_input_is_refused_before_running_node(self):
        with self.assertRaises(ValueError):
            oracle.capture(None, self.data + b" ")
        with self.assertRaises(ValueError):
            oracle.validate(self.data, {**self.report, "revision": "0" * 40})

    def test_missing_case_and_invalid_lock_evidence_are_rejected(self):
        saved = self.results.pop("new-lock")
        with self.assertRaises(ValueError):
            oracle.validate(self.data, self.report)
        self.results["new-lock"] = saved
        for mode in ["default", "auto"]:
            saved[mode]["updates"][0]["lockOnly"] = False
        with self.assertRaises(ValueError):
            oracle.validate(self.data, self.report)


if __name__ == "__main__":
    unittest.main()
