import hashlib
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from shadow import audit, audit_with_digest, REVISION


class Shadow(unittest.TestCase):
    @patch("shadow.benchmark")
    @patch("shadow.run_plan")
    def test_internal_digest_matches_exact_report_on_pass_and_difference(self, run, bench):
        data = b"snapshot"
        output = b'{ "schema": 1, "groups": [], "warnings": [] }\n'
        expected_digest = hashlib.sha256(output).hexdigest()
        report = json.loads(output)
        reference = dict(
            report, revision=REVISION, snapshot_sha256=hashlib.sha256(data).hexdigest()
        )
        run.return_value = {"child_max_rss_kib": 10}, output
        bench.return_value = dict(
            report_sha256=expected_digest, first={"child_max_rss_kib": 10},
            repeated_peak_child_rss_kib=10, repeated_median_wall_ns=100,
        )
        for warnings, budget, differences, over_budget in [
            ([], 10, 0, False),
            (["expected"], 10, 1, False),
            ([], 9, 0, True),
        ]:
            with self.subTest(warnings=warnings, budget=budget):
                inputs = (data, dict(reference, warnings=warnings), "renovo", 3, budget, 1)
                result, digest = audit_with_digest(*inputs)
                self.assertEqual(digest, expected_digest)
                self.assertEqual(result["differences"], differences)
                self.assertIs(result["over_budget"], over_budget)
                self.assertEqual(audit(*inputs), result)
                self.assertNotIn(digest, str(result))

    @unittest.skipUnless(sys.platform == "linux", "Linux accounting")
    def test_each_planner_report_is_bounded_before_parsing(self):
        data = b"private"
        report = {"schema": 1, "groups": [], "warnings": []}
        output = json.dumps(report)
        ref = dict(report, revision=REVISION, snapshot_sha256=hashlib.sha256(data).hexdigest())
        with TemporaryDirectory() as work, patch("shadow.OUTPUT_LIMIT", len(output)):
            binary = Path(work) / "planner"
            count = binary.with_suffix(".calls")
            for extra_at in (0, 1, 2, 3):
                with self.subTest(extra_at=extra_at):
                    count.write_text("0")
                    binary.write_text(
                        '#!/bin/sh\n'
                        'read n < "$0.calls"\n'
                        'n=$((n + 1))\n'
                        'echo "$n" > "$0.calls"\n'
                        f"printf '%s' '{output}'\n"
                        f'if [ "$n" = "{extra_at}" ]; then printf " "; fi\n'
                    )
                    binary.chmod(0o700)
                    if extra_at:
                        with self.assertRaisesRegex(ValueError, "output exceeds limit"):
                            audit(data, ref, str(binary), 1, 999999, 999999)
                        self.assertEqual(int(count.read_text()), extra_at)
                    else:
                        result = audit(data, ref, str(binary), 1, 999999, 999999)
                        self.assertEqual(result["differences"], 0)
                        self.assertGreaterEqual(result["peak_rss_kib"], 0)
                        self.assertEqual(int(count.read_text()), 3)

    @patch("shadow.benchmark")
    @patch("shadow.run_plan")
    def test_limits_and_duplicate_diagnostics(self, run, bench):
        data = b"private"
        report = {"schema": 1, "groups": [], "warnings": ["private", "private"]}
        output = json.dumps(report).encode()
        run.return_value = {"child_max_rss_kib": 100}, output
        bench.return_value = {"report_sha256": hashlib.sha256(output).hexdigest(),
                              "first": {"child_max_rss_kib": 200},
                              "repeated_peak_child_rss_kib": 100,
                              "repeated_median_wall_ns": 1000000}
        ref = dict(report, revision=REVISION, snapshot_sha256=hashlib.sha256(data).hexdigest(),
                   warnings=["private"])
        result = audit(data, ref, "renovo", 3, 199, 1)
        self.assertEqual(result["differences"], 1)
        self.assertEqual(result["warnings"], 2)
        self.assertTrue(result["over_budget"])
        self.assertNotIn("private", str(result))
        self.assertFalse(audit(data, ref, "renovo", 3, 200, 1)["over_budget"])
        run.return_value = {"child_max_rss_kib": 201}, output
        validation_peak = audit(data, ref, "renovo", 3, 200, 1)
        self.assertTrue(validation_peak["over_budget"])
        self.assertEqual(validation_peak["peak_rss_kib"], 201)
        with self.assertRaises(ValueError):
            audit(b"changed", ref, "renovo", 3, 200, 1)
        bench.return_value["report_sha256"] = "wrong"
        with self.assertRaises(ValueError):
            audit(data, ref, "renovo", 3, 200, 1)

    @unittest.skipUnless(sys.platform == "linux", "Linux child accounting")
    def test_four_replicas_match_the_reviewed_report_without_exposing_private_bytes(self):
        data = b"private fixture"
        report = dict(schema=1, groups=[], warnings=[])
        ref = dict(report, revision=REVISION, snapshot_sha256=hashlib.sha256(data).hexdigest())
        with TemporaryDirectory() as work:
            binary = Path(work) / "planner"
            binary.write_text("#!/bin/sh\ncat >/dev/null\nprintf '%s' '" + json.dumps(report) + "'\n")
            binary.chmod(0o700)
            result = audit(data, ref, str(binary), 1, 999999, 999999, max_total_kib=3999996)
            self.assertEqual(result["concurrent"]["concurrent_plans"], 4)
            self.assertNotIn("private", str(result))
            self.assertNotIn("sha256", str(result))
            self.assertNotIn(work, str(result))
            self.assertTrue(audit(data, ref, str(binary), 1, 999999, 999999,
                                  max_total_kib=1)["over_budget"])
            with patch("scale_gate.concurrent_plans") as launch:
                rejected = audit(data, {**ref, "warnings": ["different"]}, str(binary), 1,
                                 999999, 999999, max_total_kib=3999996)
            self.assertEqual(rejected["differences"], 1)
            launch.assert_not_called()

    @unittest.skipUnless(sys.platform == "linux", "Linux child accounting")
    def test_cli_overlap_uses_only_accepted_cases_and_redacts_private_inputs(self):
        import io
        from parallel_memory import NoOverlappingSample
        from shadow import main, OUTPUT_LIMIT

        data = b"private fixture"
        report = dict(schema=1, groups=[], warnings=[])
        output = json.dumps(report).encode()
        digest = hashlib.sha256(output).digest()
        ref = dict(report, revision=REVISION, snapshot_sha256=hashlib.sha256(data).hexdigest())
        counters = dict(simultaneous_plans=4, complete_sweeps=1,
                        sampled_peak_sum_pss_kib=16, sampled_peak_sum_rss_kib=24)
        with TemporaryDirectory() as work:
            binary = Path(work) / "private-planner"
            binary.write_bytes(b"")
            for name, warnings in (("private-a", ["private warning"]), ("private-b", [])):
                (binary.parent / f"{name}.snapshot.json").write_bytes(data)
                (binary.parent / f"{name}.reference.json").write_text(json.dumps(dict(ref, warnings=warnings)))
            with patch("sys.argv", ["shadow", work, "--binary", str(binary), "--observe-overlap",
                                    "--max-rss-kib", "100", "--max-median-ms", "1"]), \
                    patch("sys.stdout", io.StringIO()) as out, patch("sys.stderr", io.StringIO()) as err, \
                    patch("shadow.run_plan", return_value=({"child_max_rss_kib": 10}, output)), \
                    patch("shadow.benchmark", return_value=dict(
                        report_sha256=digest.hex(), first={"child_max_rss_kib": 10},
                        repeated_peak_child_rss_kib=10, repeated_median_wall_ns=100
                    )), patch("parallel_memory.observe", return_value=counters) as observe:
                self.assertEqual(main(), 1)
                observe.assert_called_once_with(binary.resolve(), [(data, digest)] * 4,
                                                output_limit=OUTPUT_LIMIT)
                first, second = map(json.loads, out.getvalue().splitlines())
                self.assertNotIn("overlap", first)
                self.assertEqual(second["overlap"], counters)
                self.assertNotIn("private", out.getvalue())
                self.assertNotIn("sha256", out.getvalue())

                observe.side_effect = NoOverlappingSample("no sweep")
                self.assertEqual(main(), 2)
                sys.argv[sys.argv.index("--observe-overlap")] = "--observe-overlap-if-available"
                out.seek(0)
                out.truncate()
                self.assertEqual(main(), 1)  # The first case still has a reference mismatch.
                first, second = map(json.loads, out.getvalue().splitlines())
                self.assertNotIn("overlap", first)
                self.assertEqual(second["overlap"], {"complete_sweeps": 0})

                for failure in (ValueError("private sampler data"), OSError("private input"),
                                RuntimeError("private sampler state"),
                                subprocess.TimeoutExpired("private planner path", 60)):
                    with self.subTest(failure=type(failure).__name__):
                        observe.side_effect = failure
                        self.assertEqual(main(), 2)
                        self.assertNotIn("private", err.getvalue())

                # The executable can change after the serial audit succeeds.
                # Path.resolve reports symlink loops as RuntimeError on Python 3.11.
                observe.reset_mock()
                binary.unlink()
                binary.symlink_to(binary)
                self.assertEqual(main(), 2)
                observe.assert_not_called()
                self.assertNotIn("private", err.getvalue())

    @unittest.skipUnless(sys.platform == "linux", "Linux child accounting")
    def test_cli_storage_diagnostics_disclose_no_private_input_or_error_path(self):
        import errno
        import io
        from shadow import main

        with TemporaryDirectory() as work:
            for suffix in ("snapshot", "reference"):
                (Path(work) / f"private.{suffix}.json").write_bytes(b"{}")
            for code, expected in (
                (errno.ENOSPC, "Shadow storage exhausted."),
                (errno.EDQUOT, "Shadow storage quota exceeded."),
                (errno.EFBIG, "Shadow file size limit exceeded."),
                (errno.EIO, "Invalid shadow corpus or planner execution failed."),
            ):
                error = OSError(code, "private detail", "private-case")
                with self.subTest(code=code), patch("shadow.audit", side_effect=error), \
                        patch("sys.argv", ["shadow", work, "--max-rss-kib", "65536",
                                           "--max-median-ms", "2000"]), \
                        patch("sys.stdout", io.StringIO()) as out, patch("sys.stderr", io.StringIO()) as err:
                    self.assertEqual(main(), 2)
                    self.assertEqual(out.getvalue(), "")
                    self.assertEqual(err.getvalue(), expected + "\n")

    def test_cli_reports_all_rejections_and_distinguishes_missing_evidence(self):
        import io
        from shadow import main
        data = b"private fixture"
        report = dict(schema=1, groups=[], warnings=[])
        ref = dict(report, revision=REVISION, snapshot_sha256=hashlib.sha256(data).hexdigest())
        with TemporaryDirectory() as work:
            binary = Path(work) / "planner"
            binary.write_text("#!/bin/sh\ncat >/dev/null\nprintf '%s' '" + json.dumps(report) + "'\n")
            binary.chmod(0o700)
            for name, warnings in (("a", ["private"]), ("b", [])):
                (binary.parent / f"{name}.snapshot.json").write_bytes(data)
                (binary.parent / f"{name}.reference.json").write_text(
                    json.dumps(dict(ref, warnings=warnings)))
            with patch("sys.argv", ["shadow", work, "--binary", str(binary), "--runs", "1",
                                    "--max-rss-kib", "999999", "--max-median-ms", "999999",
                                    "--max-total-kib", "1"]), patch("sys.stdout", io.StringIO()) as out:
                self.assertEqual(main(), 1)
                self.assertNotIn("private", out.getvalue())
                first, second = map(json.loads, out.getvalue().splitlines())
                self.assertEqual(first["differences"], 1)
                self.assertTrue(second["over_budget"])
                with patch("sys.stderr", io.StringIO()), patch(
                        "scale_gate.concurrent_plans", side_effect=ValueError("invalid concurrent RSS")):
                    self.assertEqual(main(), 2)
