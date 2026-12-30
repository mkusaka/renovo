import json
import unittest

from envelope_memory import CASES, gate, rejected_lock


class EnvelopeGate(unittest.TestCase):
    def test_only_the_unapproved_marker_differs_from_the_expected_upgrade(self):
        request = rejected_lock(1024)
        old = request["snapshot"]["files"]["package-lock.json"]
        candidate = request["candidates"]["package-lock.json"]
        self.assertTrue(old.endswith(" " * 1024) and candidate.endswith(" " * 1024))
        target = json.loads(old.replace("1.0.0", "1.2.0"))
        self.assertFalse(target.pop("marker"))
        proposed = json.loads(candidate)
        self.assertTrue(proposed.pop("marker"))
        self.assertEqual(target, proposed)
        self.assertEqual(request["snapshot"]["revision"], CASES["candidate"][0][-1])

    def test_all_archives_and_requests_are_required(self):
        good = dict(input_bytes=12601598, peak_kib=[32768, 1], median_ms=[0.5, 2000])
        metrics = dict.fromkeys(CASES, good)
        gate(metrics)
        for name in CASES:
            with self.assertRaises(ValueError):
                gate({name: good})
            for bad in [dict(peak_kib=[32769, 1]), dict(peak_kib=[1, 32769]),
                        dict(median_ms=[1, 2001]), dict(median_ms=[]),
                        dict(median_ms=[float("nan"), 1]), dict(input_bytes=1024),
                        dict(peak_kib=[True, 1]), dict(peak_kib=[1024])]:
                with self.subTest(case=name, bad=bad), self.assertRaises(ValueError):
                    gate({**metrics, name: {**good, **bad}})
