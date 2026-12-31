import gzip
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from paired_npm_batch_cost import PRIOR_SHA, pinned_case, stage_output, stage_summary
from public_npm_operator_cost import digest, encode


class NativeBatchCost(unittest.TestCase):
    def test_stage_exact_bytes_and_independent_stage_cost(self):
        rows = []
        for k in (1, 3):
            children = [
                dict(stdout_sha256=chr(97+i)*64, wall_ns=k*(i+1)*1_000_000,
                     user_seconds=.1*k, system_seconds=.02*k,
                     peak_rss_kib=100+i, output_bytes=20+i)
                for i in range(3)
            ]
            rows.append({"child_count":3, "children":children})
        self.assertEqual(stage_output(rows[0]), {"extract":"a"*64,"plan":"b"*64,"patch":"c"*64})
        stages=stage_summary(rows)
        self.assertEqual(stages["plan"]["wall"]["p50_ms"],4)
        self.assertEqual(stages["patch"]["largest_child_peak_rss_kib"],102)
        self.assertEqual(stages["patch"]["output_bytes"],44)
        bad=dict(rows[0], child_count=2)
        with self.assertRaises(ValueError): stage_output(bad)
        with self.assertRaises(ValueError): stage_summary([bad])

    def test_prior_evidence_requires_exact_hash_inputs_and_all_pair_results(self):
        count=32; key="synthetic-direct-32:bump_both"; expected="a"*64
        case=({"native_input_sha256":"d"*64,"declarations":count},)
        actual={"normalized_report_sha256":expected}
        row=dict(**case[0], normalized_report_sha256=expected)
        for phase,n in (("unsampled",4),("sampled",2)):
            row[phase]={"raw":{"renovate":[actual]*n,"renovo":[actual]*n}}
        prior=dict(scope="synthetic_direct_npm_cold_operator_scale",native_sha256=PRIOR_SHA,
                   synthetic_roster={"selected_count":count},cases={key:row})
        name="repaired-cold-npm-synthetic-32.result.json.gz"
        with tempfile.TemporaryDirectory() as work:
            d=Path(work)
            raw=encode(prior);(d/name).write_bytes(gzip.compress(raw))
            index=encode({"raw_checkpoint_matches_final_all_pairs":True,"files":{name:{"raw_bytes":len(raw),"decompressed_sha256":digest(raw)}}})
            (d/"repaired-cold-npm-evidence.json").write_bytes(index)
            with patch("paired_npm_batch_cost.INDEX_SHA",digest(index)):
                self.assertEqual(pinned_case(count,case,d),expected)
                bad=({"native_input_sha256":"e"*64,"declarations":count},)
                with self.assertRaises(ValueError): pinned_case(count,bad,d)
                (d/name).write_bytes(gzip.compress(raw+b" "))
                with self.assertRaises(ValueError): pinned_case(count,case,d)


if __name__ == "__main__":
    unittest.main()
