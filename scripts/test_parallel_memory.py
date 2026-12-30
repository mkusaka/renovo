import unittest
from parallel_memory import rollup


class Rollup(unittest.TestCase):
    def test_counts_only_full_rss_and_proportional_totals(self):
        data = "abc [rollup]\nRss: 20 kB\nPss: 12 kB\nPss_Anon: 10 kB\nPss_File: 2 kB\n"
        self.assertEqual(rollup(data), (20, 12))
        for bad in ("", data * 2, data.replace("12", "21"), data.replace("12", "0"),
                    data.replace("12", "１"), data.replace("20", "-1"), data.replace("kB", "B"),
                    data.replace("Pss:", "Pss_File:"), data.replace("Rss:", "RssAnon:")):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                rollup(bad)
