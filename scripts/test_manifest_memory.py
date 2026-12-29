import unittest
from manifest_memory import gate


class LargeManifestGate(unittest.TestCase):
    def test_both_copies_are_bounded(self):
        report = dict(report_sha256="4b1869e938fe918568cf46f867f48c8491946cfaa0b7f973425acceaf6d553d9",
                      peak_kib=[65536, 1], median_ms=[1, 5000])
        gate(report)
        for bad in [dict(peak_kib=[65537, 1]), dict(peak_kib=[1, 65537]),
                    dict(median_ms=[1, 5001]), dict(median_ms=[]),
                    dict(report_sha256="0"*64)]:
            with self.assertRaises(ValueError):
                gate({**report, **bad})
