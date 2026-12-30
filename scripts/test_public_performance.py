import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import benchmark
import public_performance as perf

FILES = {"package.json": '{"dependencies":{"demo":"1.0.0"}}', "renovate.json5": "excluded"}
DEPS = [{"name": "demo", "manager": "npm", "datasource": "npm", "current": "1.0.0"}]


class PublicPerformance(unittest.TestCase):
    def test_changed_build_cannot_label_matched_timings_with_stale_digest(self):
        for changed, replacement in (("candidate", True), ("baseline", False)):
            with self.subTest(changed=changed), TemporaryDirectory() as directory:
                root = Path(directory)
                candidate, baseline = root / "candidate", root / "baseline"
                candidate.write_bytes(b"candidate")
                baseline.write_bytes(b"baseline")
                args = ["public_performance.py", "snapshot", "--binary", str(candidate),
                        "--baseline", str(baseline), "--max-rss-kib", "150", "--max-median-ms", "1"]

                def change_after_timing(*_):
                    path = root / changed
                    if replacement:
                        other = root / "replacement"
                        other.write_bytes(b"candidate")
                        other.replace(path)
                    else:
                        path.write_bytes(b"modified")
                    return (dict(peak_rss_kib=80, median_ns=1), dict(peak_rss_kib=100, median_ns=1))

                output = io.StringIO()
                with patch.object(sys, "platform", "linux"), patch.object(sys, "argv", args), \
                        patch.object(Path, "read_bytes", return_value=b'{"project":{"files":{}}}'), \
                        patch.object(perf, "read_files", return_value=FILES), \
                        patch.object(perf, "matched", side_effect=change_after_timing), \
                        contextlib.redirect_stdout(output):
                    self.assertEqual(perf.main(), 1)
                self.assertEqual(output.getvalue(), "project benchmark failed\n")

    def test_comparisons_require_full_input_and_report_hashes_in_both_orders(self):
        sample = dict(snapshot_sha256="a" * 64, report_sha256="b" * 64,
                      input_bytes=7, repeated_runs=3)
        for first in (True, False):
            with patch.object(perf, "measure", side_effect=[dict(sample, peak_rss_kib=n)
                                                           for n in (11, 12)]) as measure:
                current, previous = perf.matched("new", "old", FILES, 3, first)
            self.assertEqual([call.args[0] for call in measure.call_args_list],
                             ["old", "new"] if first else ["new", "old"])
            self.assertEqual(current["peak_rss_kib"], 12 if first else 11)
            self.assertEqual(previous["peak_rss_kib"], 11 if first else 12)
            for key in ("snapshot_sha256", "report_sha256"):
                changed = {**sample, key: sample[key][:-1] + "c"}
                with patch.object(perf, "measure", side_effect=[sample, changed]), \
                        self.assertRaisesRegex(ValueError, "unmatched"):
                    perf.matched("new", "old", FILES, 3, first)

    def test_optional_growth_gate_uses_raw_peaks_and_keeps_absolute_limit(self):
        args = ["public_performance.py", "snapshot", "--binary", __file__, "--baseline", perf.__file__,
                "--max-rss-kib", "150", "--max-median-ms", "1", "--max-rss-growth-percent", "10"]
        for old, new, status in [(100, 110, 0), (100, 111, 1), (150, 151, 1), (0, 0, 1)]:
            output = io.StringIO()
            rows = (dict(peak_rss_kib=new, median_ns=1), dict(peak_rss_kib=old, median_ns=1))
            with patch.object(sys, "platform", "linux"), patch.object(sys, "argv", args), \
                    patch.object(Path, "read_bytes", return_value=b'{"project":{"files":{}}}'), \
                    patch.object(perf, "read_files", return_value=FILES), \
                    patch.object(perf, "matched", return_value=rows), contextlib.redirect_stdout(output):
                self.assertEqual(perf.main(), status)
            result = json.loads(output.getvalue().split(" ", 1)[1])
            self.assertEqual(result["baseline"]["binary_sha256"],
                             hashlib.sha256(Path(perf.__file__).read_bytes()).hexdigest())
            self.assertNotIn(perf.__file__, output.getvalue())

    def test_median_growth_uses_unrounded_nanoseconds_independently_of_peak(self):
        args = ["public_performance.py", "snapshot", "--binary", __file__, "--baseline", perf.__file__,
                "--max-rss-kib", "150", "--max-median-ms", "1", "--max-median-growth-percent", "10"]
        for old, new, status in [(100_000, 110_000, 0), (100_000, 110_000.5, 1),
                                 (999_999, 1_000_001, 1), (0, 1, 1)]:
            rows = (dict(peak_rss_kib=80, median_ns=new), dict(peak_rss_kib=100, median_ns=old))
            with patch.object(sys, "platform", "linux"), patch.object(sys, "argv", args), \
                    patch.object(Path, "read_bytes", return_value=b'{"project":{"files":{}}}'), \
                    patch.object(perf, "read_files", return_value=FILES), \
                    patch.object(perf, "matched", return_value=rows), contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(perf.main(), status)

    def test_control_input_and_peak_across_first_and_repeat_runs(self):
        for peaks in ((40, 30, 20, 10), (10, 20, 40, 30)):
            packets = []

            report = b'{"schema":1}'
            digest = hashlib.sha256(report).hexdigest()

            def capture(binary, snapshot, command, *, output_limit, digest_only=False):
                self.assertEqual(digest_only, bool(packets))
                self.assertEqual(output_limit, 8 << 20)
                self.assertEqual(command, "plan")
                snapshot.seek(0)
                packets.append(snapshot.read())
                i = len(packets) - 1
                return {"wall_ns": (80, 30, 10, 20)[i], "child_max_rss_kib": peaks[i]}, digest if digest_only else report

            extraction = SimpleNamespace(stdout=json.dumps(DEPS).encode())
            with patch.object(perf.subprocess, "run", return_value=extraction) as run, \
                    patch.object(benchmark, "run_plan", side_effect=capture), \
                    patch.object(perf, "launch_control", return_value=50):
                row = perf.measure("local", FILES, 3)
            self.assertEqual(run.call_args.args[0], ["local", "extract"])
            self.assertEqual(run.call_args.kwargs["env"], {})
            self.assertNotIn("renovate.json5", json.loads(run.call_args.kwargs["input"])["files"])
            self.assertEqual(len(packets), 4)
            self.assertEqual(len(set(packets)), 1)
            body = json.loads(packets[0])
            self.assertEqual(body["files"], {"package.json": FILES["package.json"]})
            self.assertEqual(body["releases"], {"npm:demo": ["1.0.0", "1.0.1"]})
            self.assertEqual(row["input_bytes"], len(packets[0]))
            self.assertEqual(row["snapshot_sha256"], hashlib.sha256(packets[0]).hexdigest())
            self.assertEqual(row["report_sha256"], digest)
            self.assertEqual(row["repeated_runs"], 3)
            self.assertEqual(row["median_ns"], 20)
            self.assertEqual(row["peak_rss_kib"], 40)
            self.assertEqual(row["noop_child_peak_rss_kib"], 50)

    def test_unstable_output_is_rejected(self):
        with patch.object(perf, "prepare", return_value=b"body"), \
                patch.object(perf, "launch_control", return_value=10), \
                patch.object(benchmark, "run_plan", side_effect=[({}, b'{"schema":1}'), ({}, "two")]), \
                self.assertRaisesRegex(ValueError, "output changed"):
            perf.measure("local", FILES, 1)

    @unittest.skipUnless(sys.platform == "linux", "Linux child accounting")
    def test_actual_wait4_for_each_plan_pid_and_rewound_stdin(self):
        # Redirect plan to an isolated interpreter reading the identical stdin.
        # Assert against the kernel values observed, never a host-specific RSS.
        real_spawn, real_wait = os.posix_spawnp, os.wait4
        samples = []
        pids = []
        code = ("import sys,json,hashlib; data=sys.stdin.buffer.read(); "
                "print(json.dumps(dict(schema=1,digest=hashlib.sha256(data).hexdigest())))")

        def spawn(binary, argv, env, **options):
            self.assertEqual((binary, argv, env), ("local", ["local", "plan"], {}))
            pid = real_spawn(sys.executable, [sys.executable, "-I", "-S", "-c", code], env, **options)
            pids.append(pid)
            return pid

        def wait(pid, flags):
            result = real_wait(pid, flags)
            samples.append((result[0], result[2].ru_maxrss))
            return result

        data = b'{"used":"byte-for-byte"}'
        with patch.object(os, "posix_spawnp", side_effect=spawn), \
                patch.object(os, "wait4", side_effect=wait), \
                patch.object(perf, "prepare", return_value=data), \
                patch.object(perf, "launch_control", return_value=0):
            row = perf.measure("local", FILES, 2)
        expected = json.dumps(dict(schema=1, digest=hashlib.sha256(data).hexdigest())) + "\n"
        self.assertEqual(row["report_sha256"], hashlib.sha256(expected.encode()).hexdigest())
        self.assertEqual(len(samples), 3)
        self.assertEqual([pid for pid, _ in samples], pids)
        self.assertEqual(row["peak_rss_kib"], max(rss for _, rss in samples))

    def test_budgets_use_raw_values_and_failures_are_redacted(self):
        args = ["public_performance.py", "snapshot", "--binary", __file__,
                "--max-rss-kib", "100", "--max-median-ms", "1"]
        for sample, status in [
            (dict(peak_rss_kib=100, median_ns=1_000_000), 0),
            (dict(peak_rss_kib=101, median_ns=1), 1),
            (dict(peak_rss_kib=99, median_ms=1.0, median_ns=1_000_001), 1),
            (subprocess.TimeoutExpired("private-marker", 10), 1),
        ]:
            output = io.StringIO()
            with patch.object(sys, "platform", "linux"), patch.object(sys, "argv", args), \
                    patch.object(Path, "read_bytes", return_value=b'{"project":{"files":{}}}'), \
                    patch.object(perf, "read_files", return_value=FILES), \
                    patch.object(perf, "measure", side_effect=[sample]), contextlib.redirect_stdout(output):
                self.assertEqual(perf.main(), status)
            self.assertNotIn("private-marker", output.getvalue())
            self.assertNotIn(__file__, output.getvalue())
            if not status:
                self.assertIn(hashlib.sha256(Path(__file__).read_bytes()).hexdigest(), output.getvalue())


class ConcurrentReplay(unittest.TestCase):
    def test_failed_serial_control_does_not_shift_inventory_pairs(self):
        args = ["public_performance.py", "snapshot", "--binary", __file__,
                "--max-rss-kib", "64", "--max-median-ms", "1", "--observe-overlap"]
        cases = {str(i): {"files": {}} for i in range(4)}
        inputs = [str(i).encode() for i in range(4)]
        digests = [hashlib.sha256(data).digest() for data in inputs]
        for bad_index in (0, 1):
            with self.subTest(bad_index=bad_index):
                rows = [dict(input_bytes=len(data), snapshot_sha256=digest.hex(),
                             report_sha256=digest.hex(), peak_rss_kib=4, median_ns=1)
                        for data, digest in zip(inputs, digests, strict=True)]
                rows[bad_index] = ValueError("failed serial report")
                with patch.object(sys, "platform", "linux"), patch.object(sys, "argv", args), \
                        patch.object(Path, "read_bytes", return_value=json.dumps(cases).encode()), \
                        patch.object(perf, "read_files", return_value=FILES), \
                        patch.object(perf, "measure", side_effect=rows), \
                        patch.object(perf, "prepare", side_effect=inputs[:bad_index] + inputs[bad_index + 1:]), \
                        patch.object(perf, "observe", return_value={}) as observe, \
                        contextlib.redirect_stdout(io.StringIO()):
                    self.assertEqual(perf.main(), 1)
                observe.assert_called_once()
                self.assertEqual(observe.call_args.args[1],
                                 [(inputs[2], digests[2]), (inputs[3], digests[3])] * 2)

    def test_optional_overlap_replays_exact_serial_controls(self):
        args = ["public_performance.py", "snapshot", "--binary", __file__,
                "--max-rss-kib", "64", "--max-median-ms", "1", "--observe-overlap"]
        cases = {str(i): {"files": {}} for i in range(3)}
        inputs = [b"first", b"second", b"third"]
        input_hashes = [hashlib.sha256(data).hexdigest() for data in inputs]
        report_hashes = [hashlib.sha256(b"report" + data).digest() for data in inputs]
        rows = [dict(input_bytes=len(data), snapshot_sha256=key, report_sha256=digest.hex(),
                     peak_rss_kib=4, median_ns=1)
                for data, key, digest in zip(inputs, input_hashes, report_hashes, strict=True)]
        sample = dict(complete_sweeps=3, sampled_peak_sum_pss_kib=16, sampled_peak_sum_rss_kib=24)
        output = io.StringIO()
        with patch.object(sys, "platform", "linux"), patch.object(sys, "argv", args), \
                patch.object(Path, "read_bytes", return_value=json.dumps(cases).encode()), \
                patch.object(perf, "read_files", return_value=FILES), \
                patch.object(perf, "measure", side_effect=rows), \
                patch.object(perf, "prepare", side_effect=inputs), \
                patch.object(perf, "concurrent_plans") as budget, \
                patch.object(perf, "observe", side_effect=[sample, ValueError("private")]) as observe, \
                contextlib.redirect_stdout(output):
            self.assertEqual(perf.main(), 1)
        budget.assert_not_called()
        expected = list(zip(inputs, report_hashes, strict=True))
        self.assertEqual([call.args[1] for call in observe.call_args_list],
                         [expected[:2] * 2, [expected[2]] * 4])
        lines = output.getvalue().splitlines()
        self.assertNotIn("overlap", json.loads(lines[0].split(" ", 1)[1]))
        self.assertEqual(json.loads(lines[1].split(" ", 1)[1])["overlap"],
                         {**sample, "input_sha256": input_hashes[:2]})
        self.assertEqual(lines[2], "2 benchmark failed")

    def test_pair_then_repeat_odd_tail_and_bind_every_report(self):
        args = ["public_performance.py", "snapshot", "--binary", __file__,
                "--max-rss-kib", "64", "--max-median-ms", "1", "--max-total-kib", "192"]
        cases = {str(i): {"files": {}} for i in range(3)}
        inputs = [b"first", b"second", b"third"]
        rows = [dict(input_bytes=len(data), snapshot_sha256=hashlib.sha256(data).hexdigest(),
                     report_sha256=str(i), peak_rss_kib=4, median_ns=1)
                for i, data in enumerate(inputs)]
        with patch.object(sys, "platform", "linux"), patch.object(sys, "argv", args), \
                patch.object(Path, "read_bytes", return_value=json.dumps(cases).encode()), \
                patch.object(perf, "read_files", return_value=FILES), \
                patch.object(perf, "measure", side_effect=rows), \
                patch.object(perf, "prepare", side_effect=inputs), \
                patch.object(perf, "concurrent_plans", side_effect=[{}, ValueError("over")]) as run, \
                contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(perf.main(), 1)
        self.assertEqual([call.args[1] for call in run.call_args_list],
                         [[(b"first", "0"), (b"second", "1")], [(b"third", "2")] * 2])
        for call in run.call_args_list:
            self.assertEqual((call.args[2], call.kwargs), (64, {"max_total_kib": 192}))
        with patch.object(perf, "prepare", return_value=b"other"), self.assertRaises(ValueError):
            perf.concurrent_input("cli", FILES, rows[0])


class FrozenCatalog(unittest.TestCase):
    def test_duplicate_invalid_and_incomplete_catalogs_fail(self):
        snapshot = json.dumps(perf.snapshot_input(FILES, {}), sort_keys=True).encode()
        entry = dict(snapshot_sha256=hashlib.sha256(snapshot).hexdigest(), releases={})
        catalog = dict(schema=1, projects={"project": entry})
        with TemporaryDirectory() as directory:
            path = Path(directory, "catalog.json")
            path.write_text(json.dumps(catalog))
            self.assertEqual(perf.read_catalog(path, {"project": {}}), catalog["projects"])
            invalid = [
                '{"schema":1,"schema":1,"projects":{}}',
                json.dumps(dict(catalog, schema=True)),
                json.dumps(dict(catalog, projects={})),
                json.dumps(dict(catalog, projects={"project": entry, "extra": entry})),
                json.dumps(dict(catalog, projects={"project": dict(entry, snapshot_sha256="a")})),
                json.dumps(dict(catalog, projects={"project": dict(entry, releases={"go:x": [1]})})),
            ]
            for raw in invalid:
                with self.subTest(raw=raw):
                    path.write_text(raw)
                    with self.assertRaises(ValueError):
                        perf.read_catalog(path, {"project": {}})

    def test_same_frozen_bytes_reach_both_builds_and_overlap_without_extract(self):
        project = {"project": {"files": {}}}
        releases = {"npm:demo": ["1.0.0", "1.0.1"]}
        expected = json.dumps(perf.snapshot_input(FILES, releases), sort_keys=True).encode()
        digest = hashlib.sha256(expected).hexdigest()
        report = hashlib.sha256(b"report").hexdigest()
        sample = dict(snapshot_sha256=digest, report_sha256=report, input_bytes=len(expected),
                      repeated_runs=5, peak_rss_kib=30, median_ns=1)
        with TemporaryDirectory() as directory:
            catalog = Path(directory, "catalog.json")
            catalog.write_text(json.dumps({
                "schema": 1, "projects": {"project": {"snapshot_sha256": digest, "releases": releases}},
            }))
            args = ["public_performance.py", "snapshot", "--binary", __file__, "--baseline", perf.__file__,
                    "--frozen-catalog", str(catalog), "--max-rss-kib", "150", "--max-median-ms", "1",
                    "--observe-overlap"]
            output = io.StringIO()
            with patch.object(sys, "platform", "linux"), patch.object(sys, "argv", args), \
                    patch.object(Path, "read_bytes", return_value=json.dumps(project).encode()), \
                    patch.object(perf, "read_files", return_value=FILES), \
                    patch.object(perf, "frozen_snapshot", wraps=perf.frozen_snapshot) as freeze, \
                    patch.object(perf, "prepare") as prepare, \
                    patch.object(perf, "measure_snapshot", side_effect=[dict(sample), dict(sample)]) as measure, \
                    patch.object(perf, "observe", return_value={}) as observe, contextlib.redirect_stdout(output):
                self.assertEqual(perf.main(), 0)
                freeze.assert_called_once()
                prepare.assert_not_called()
                self.assertEqual([call.args for call in measure.call_args_list],
                                 [(Path(perf.__file__).resolve(), expected, 5),
                                  (Path(__file__).resolve(), expected, 5)])
                self.assertEqual(observe.call_args.args[1], [(expected, bytes.fromhex(report))] * 4)
            self.assertEqual(json.loads(output.getvalue().split(" ", 1)[1])["snapshot_sha256"], digest)

    def test_changed_frozen_catalog_or_manifest_fails_snapshot_pin(self):
        entry = dict(snapshot_sha256=hashlib.sha256(
            json.dumps(perf.snapshot_input(FILES, {}), sort_keys=True).encode()
        ).hexdigest(), releases={})
        with self.assertRaisesRegex(ValueError, "snapshot digest mismatch"):
            perf.frozen_snapshot({**FILES, "package.json": "{}"}, entry)
        with self.assertRaisesRegex(ValueError, "snapshot digest mismatch"):
            perf.frozen_snapshot(FILES, dict(entry, releases={"npm:demo": ["9.0.0"]}))
