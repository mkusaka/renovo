"""Check matched sparse and dense plan comparison controls."""
import contextlib
import hashlib
import io
import json
import sys
import unittest
from unittest.mock import patch

import scale
from workspace_scale import OUTPUT_LIMIT


def fixture_report():
    dep = dict(manager="npm", datasource="npm", file="package.json", name="dep-0", current="1.0.0")
    job = dict(manager="npm", workspace=".", updates=[dict(dep=dep, next="1.1.0")])
    group = dict(name="all", checked_files=["package.json"], jobs=[job])
    return json.dumps(dict(schema=1, warnings=[], dependencies=1, groups=[group])).encode()


class Scale(unittest.TestCase):
    def test_default_keeps_sparse_fixture_and_benchmark_calls(self):
        row = {"report_sha256": "matched"}
        args = ["scale", "before", "after", "--count", "5", "--releases", "3", "--runs", "2"]
        with patch.object(sys, "argv", args), patch.object(sys, "platform", "linux"), \
                patch.object(scale, "benchmark", return_value=row) as benchmark, \
                patch.object(scale, "run_plan") as audit, contextlib.redirect_stdout(io.StringIO()) as out:
            scale.main()
        fixture = scale.fixture(5, 3)
        self.assertEqual([call.args for call in benchmark.call_args_list],
                         [("before", fixture, 2), ("after", fixture, 2)])
        self.assertTrue(all(not call.kwargs for call in benchmark.call_args_list))
        self.assertEqual(json.loads(out.getvalue()), {"before": row, "after": row})
        audit.assert_not_called()

    def test_dense_requires_audited_stable_matching_reports(self):
        report = fixture_report()
        rollback = dict(report_sha256=hashlib.sha256(report).hexdigest())
        fixture = scale.dense_fixture(1)
        args = ["scale", "before", "after", "--dense", "--count", "1"]

        def audit(binary, snapshot, *, output_limit):
            self.assertEqual(output_limit, OUTPUT_LIMIT)
            snapshot.seek(0)
            self.assertEqual(snapshot.read(), fixture)
            return {}, report + b" " if mode == "drift" and binary == "after" else audit_report

        for mode in ("ok", "drift", "invalid", "mismatch"):
            with self.subTest(mode=mode):
                audit_report = b'{"schema":1,"groups":[]}' if mode == "invalid" else report
                before = dict(report_sha256=hashlib.sha256(audit_report).hexdigest())
                after = {"report_sha256": "different"} if mode == "mismatch" else before
                with patch.object(sys, "argv", args), patch.object(sys, "platform", "linux"), \
                        patch.object(scale, "benchmark", side_effect=[before, after]) as benchmark, \
                        patch.object(scale, "run_plan", side_effect=audit) as run, \
                        contextlib.redirect_stdout(io.StringIO()) as out, \
                        contextlib.redirect_stderr(io.StringIO()):
                    if mode == "ok":
                        scale.main()
                        self.assertEqual(json.loads(out.getvalue()), {"before": rollback, "after": rollback})
                    else:
                        with self.assertRaises(SystemExit) as failed:
                            scale.main()
                        self.assertEqual(failed.exception.code, 1)
                        self.assertFalse(out.getvalue())
                self.assertEqual([call.args for call in benchmark.call_args_list],
                                 [("before", fixture, 3), ("after", fixture, 3)])
                self.assertEqual(run.call_count, {"ok": 2, "drift": 2, "invalid": 1, "mismatch": 0}[mode])
