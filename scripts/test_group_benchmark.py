"""Smoke-test benchmark protocol and validation without installing upstream."""

import json
import sys
import unittest

import group_benchmark as bench


@unittest.skipUnless(sys.platform == "linux", "benchmark requires Linux procfs")
class BenchmarkTest(unittest.TestCase):
    def setUp(self):
        capture = bench.load((bench.FIXTURE.parent / "groups.reference.json").read_bytes())
        self.expected = bench.normalize(capture, reference=True)
        self.reply = json.dumps({"groups": capture["groups"], "warnings": []})

    def run_fixture(self, reply):
        program = (
            "import sys\n"
            "print('ready', flush=True)\n"
            "while sys.stdin.buffer.read(1):\n"
            f"    print({reply!r}, flush=True)\n"
        )
        return bench.measure([sys.executable, "-B", "-c", program], None, 2, self.expected)

    def test_startup_first_and_repeated_separate(self):
        result = self.run_fixture(self.reply)
        self.assertEqual(len(result["repeated"]), 2)
        for sample in [result["startup"], result["first"], *result["repeated"]]:
            self.assertGreater(sample["wall_ns"], 0)
            self.assertGreater(sample["peak_rss_kib"], 0)

    def test_divergence_aborts_benchmark(self):
        with self.assertRaises(ValueError):
            self.run_fixture('{"groups":[],"warnings":[]}')


if __name__ == "__main__":
    unittest.main()
