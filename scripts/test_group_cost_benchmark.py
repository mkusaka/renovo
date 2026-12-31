"""Pure tests of paired worker accounting without executing upstream code."""
import hashlib
import json
import tempfile
from pathlib import Path
import sys
import unittest

from compare import normalize

from group_cost_benchmark import Checkpoint, aggregate_area, cpu_delta, expected_digest, fixture, latency, measure, observed_area, HZ


class GroupCostBenchmark(unittest.TestCase):
    def test_checkpoint_is_exclusive_and_preserves_only_explicit_complete_pairs(self):
        with tempfile.TemporaryDirectory() as directory:
            path=Path(directory)/"raw.jsonl"
            with Checkpoint(path) as recorder:
                recorder.record("started",revision="test")
                recorder.record("pair_started",case="small",phase="unsampled",round=1)
                recorder.record("pair_completed",case="small",phase="unsampled",round=1,
                                rows={"renovate":{"example":10},"renovo":{"example":1}})
                recorder.record("pair_started",case="small",phase="unsampled",round=2)
                # The later interrupted pair is visible but has no measurements;
                # neither final verification nor whole-run completion is inferred.
                records=[json.loads(line) for line in path.read_text().splitlines()]
                self.assertEqual([row["event"] for row in records],
                                 ["started","pair_started","pair_completed","pair_started"])
                self.assertEqual(records[2]["rows"]["renovo"],{"example":1})
                self.assertNotIn("rows",records[-1])
                self.assertNotIn("completed",[row["event"] for row in records])
                with self.assertRaises(FileExistsError):
                    Checkpoint(path)

    def test_observed_area_caps_gaps_and_never_invents_unobserved_time(self):
        samples=[(0,100,50),(10_000_000,200,100),
                 (100_000_000,300,150),(110_000_000,500,200)]
        report=observed_area(samples)
        self.assertEqual(report["observed_intervals"],2)
        self.assertAlmostEqual(report["observed_seconds"],.02)
        self.assertAlmostEqual(report["max_gap_ms"],90)
        self.assertAlmostEqual(report["rss_gib_seconds"],(.01*150+.01*400)/(1<<20))
        self.assertAlmostEqual(report["pss_gib_seconds"],(.01*75+.01*175)/(1<<20))
        self.assertAlmostEqual(report["mean_rss_kib"],275)
        self.assertEqual(report["peak_sample_rss_kib"],500)
        # A phase can only claim intervals wholly observed within it.
        phase=observed_area(samples,(5_000_000,110_000_000))
        self.assertEqual(phase["observed_intervals"],1)
        self.assertAlmostEqual(phase["observed_seconds"],.01)
        self.assertAlmostEqual(phase["mean_rss_kib"],400)
        empty=observed_area(samples,(12_000_000,90_000_000))
        self.assertEqual(empty["observed_intervals"],0)
        self.assertNotIn("rss_gib_seconds", empty)

    def test_no_samples_and_invalid_interval(self):
        for samples in ([],[(0,10,5)],[(0,10,5),(100_000_000,10,5)]):
            observed=observed_area(samples)
            self.assertEqual(observed["observed_intervals"],0)
            self.assertNotIn("pss_gib_seconds",observed)
        with self.assertRaises(ValueError):
            observed_area([(1,10,5),(1,10,5)])
        with self.assertRaises(ValueError):
            observed_area([(0,5,8),(1,5,8)])

    def test_aggregate_area_retains_unobserved_worker_and_phase(self):
        valid=observed_area([(0,100,50),(10_000_000,100,50)])
        missing=observed_area([])
        rows=[{"memory": {k:valid for k in ("all_observed","startup","first","warm")}},
              {"memory": {k:(missing if k != "warm" else valid) for k in ("all_observed","startup","first","warm")}}]
        result=aggregate_area(rows)
        self.assertEqual(result["startup"]["sampled_workers"],2)
        self.assertEqual(result["startup"]["workers_with_valid_intervals"],1)
        self.assertAlmostEqual(result["startup"]["observed_seconds"],.01)
        self.assertAlmostEqual(result["startup"]["mean_pss_kib"],50)
        self.assertEqual(result["warm"]["observed_intervals"],2)
        self.assertAlmostEqual(result["warm"]["observed_seconds"],.02)
        self.assertAlmostEqual(result["warm"]["mean_rss_kib"],100)
        all_missing=aggregate_area([{"memory":{k:missing for k in ("all_observed","startup","first","warm")}}])
        self.assertNotIn("pss_gib_seconds",all_missing["warm"])

    def test_latency_cpu_and_fixture_identity(self):
        report=latency([{"wall_ns":i*1_000_000} for i in [1,3,2,4]])
        self.assertEqual(report,{"samples":4,"p50_ms":2.5,"p95_ms":4.0,"throughput_per_second":400.0})
        cpu=cpu_delta((1,2),(1+HZ,2+HZ*2))
        self.assertEqual(cpu,{"user_seconds":1.0,"system_seconds":2.0,"total_seconds":3.0})
        with self.assertRaises(ValueError):
            cpu_delta((2,1),(1,3))
        for dense in (False,True):
            data,expected=fixture(dense)
            self.assertEqual((data,expected),fixture(dense))
            self.assertEqual(len(hashlib.sha256(data).hexdigest()),64)
            self.assertEqual(len(expected_digest(expected)),64)
        self.assertGreater(len(fixture(True)[0]),len(fixture(False)[0]))


    @unittest.skipUnless(sys.platform=="linux" and Path("/proc/self/smaps_rollup").exists(),
                         "Linux worker accounting")
    def test_small_synthetic_worker_is_audited_sampled_and_reaped(self):
        expected=normalize(dict(schema=1,groups=[],warnings=[]),reference=True)
        code="""import sys,time
print('ready',flush=True)
while sys.stdin.buffer.read(1)==b'+':
 time.sleep(.01)
 print('{"groups":[],"warnings":[]}',flush=True)
"""
        result=measure([sys.executable,"-I","-S","-c",code],None,expected,3,sampled=True)
        self.assertEqual(len(result["warm"]),3)
        self.assertGreater(result["wait4_peak_rss_kib"],0)
        self.assertGreater(result["memory"]["all_observed"]["observed_intervals"],0)
        self.assertGreater(result["memory"]["all_observed"]["pss_gib_seconds"],0)
        bad=code.replace('{"groups":[],"warnings":[]}', 'invalid')
        with self.assertRaises(ValueError):
            measure([sys.executable,"-I","-S","-c",bad],None,expected,1)


if __name__=="__main__":
    unittest.main()
