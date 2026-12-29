import unittest

from envelope_memory import CASES, gate


class EnvelopeGate(unittest.TestCase):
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
