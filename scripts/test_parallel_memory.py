import os
import sys
import unittest
from parallel_memory import rollup


def pipe_output(data):
    reader, writer = os.pipe()
    with os.fdopen(writer, "wb") as output:
        output.write(data)
    return os.fdopen(reader, "rb")


@unittest.skipUnless(sys.platform == "linux", "Linux concurrent accounting")
class RealCapture(unittest.TestCase):
    def test_exact_limit_overproducer_and_timeout_reap_all_children(self):
        import hashlib
        from pathlib import Path
        import subprocess
        from tempfile import TemporaryDirectory
        from unittest.mock import patch
        from parallel_memory import NoOverlappingSample, observe

        binary = Path(sys.executable).resolve()
        limit = 4096
        report = b"x" * limit
        cases = [(b"input", hashlib.sha256(report).digest())] * 4
        spawn = subprocess.Popen
        for command, outcome in (
            ("os.write(1, b'x' * 4096)", "pass"),
            ("while True: os.write(1, b'x' * 4096)", "output exceeds limit"),
            ("time.sleep(30)", "output deadline exceeded"),
        ):
            with self.subTest(outcome=outcome), TemporaryDirectory() as work:
                Path(work, "plan").write_text("import os, time\n" + command + "\n")
                launched = []

                def launch(*args, **options):
                    child = spawn(*args, cwd=work, **options)
                    launched.append(child)
                    return child

                with patch("parallel_memory.subprocess.Popen", side_effect=launch), \
                        patch("parallel_memory.OBSERVATION_SECONDS", 2):
                    if outcome == "pass":
                        try:
                            observed = observe(binary, cases, output_limit=limit)
                        except NoOverlappingSample:
                            pass  # The typed result is raised only after matching every report.
                        else:
                            self.assertGreater(observed["complete_sweeps"], 0)
                    else:
                        with self.assertRaisesRegex(ValueError, outcome):
                            observe(binary, cases, output_limit=limit)
                self.assertEqual(len(launched), 4)
                self.assertTrue(all(child.poll() is not None and child.stdout.closed for child in launched))


class Rollup(unittest.TestCase):
    def test_tail_observation_tracks_only_live_children_and_verifies_every_report(self):
        import hashlib
        from unittest.mock import Mock, patch
        from parallel_memory import drain_until, observe_tail

        reports = [f"report-{index}".encode() for index in range(4)]
        cases = [(report, hashlib.sha256(report).digest()) for report in reports]
        for drift in (False, True):
            with self.subTest(drift=drift):
                active = 4
                children = []

                def spawn(*_args, **_options):
                    index = len(children)
                    output = b"drift" if drift and index == 3 else reports[index]
                    child = Mock(pid=100 + index, stdout=pipe_output(output))
                    child.poll.side_effect = lambda: None if index < active else 0
                    child.wait.return_value = 0
                    children.append(child)
                    return child

                def drain(*args):
                    nonlocal active
                    drain_until(*args)
                    active = max(active - 1, 0)

                with patch("parallel_memory.subprocess.Popen", side_effect=spawn), \
                        patch("parallel_memory.Path.samefile", return_value=True) as image, \
                        patch("parallel_memory.Path.read_text", return_value="Rss: 20 kB\nPss: 12 kB\n"), \
                        patch("parallel_memory.drain_until", side_effect=drain):
                    if drift:
                        with self.assertRaisesRegex(ValueError, "concurrent report drift"):
                            observe_tail("binary", cases)
                    else:
                        self.assertEqual(observe_tail("binary", cases), {
                            "by_active_count": {
                                str(width): dict(complete_sweeps=1, sampled_peak_sum_rss_kib=20 * width,
                                                 sampled_peak_sum_pss_kib=12 * width)
                                for width in range(1, 5)
                            }
                        })
                self.assertEqual(image.call_count, 10)
                self.assertTrue(all(child.stdout.closed for child in children))
                self.assertTrue(all(child.wait.called for child in children))

    def test_procfs_exit_race_does_not_hide_a_missing_executable(self):
        import errno
        import hashlib
        from unittest.mock import Mock, patch
        from parallel_memory import NoOverlappingSample, observe

        cases = [(b"input", hashlib.sha256(b"report").digest())] * 4
        for error, expected in (
            (FileNotFoundError(errno.ENOENT, "entry missing", "/proc/123/exe"), NoOverlappingSample),
            (ProcessLookupError(errno.ESRCH, "child exiting"), NoOverlappingSample),
            (FileNotFoundError(errno.ENOENT, "binary missing", "missing"), FileNotFoundError),
        ):
            def spawn(*_args, **_options):
                child = Mock(pid=123, stdout=pipe_output(b"report"))
                child.poll.side_effect = [None, 0]
                child.wait.return_value = 0
                return child

            with patch("parallel_memory.subprocess.Popen", side_effect=spawn), \
                    patch("parallel_memory.Path.samefile", side_effect=error), self.assertRaises(expected):
                observe("missing", cases)

    def test_no_samples_is_reported_only_after_matched_successful_plans(self):
        import hashlib
        from unittest.mock import Mock, patch
        from parallel_memory import NoOverlappingSample, observe

        cases = [(b"input", hashlib.sha256(b"report").digest())] * 4
        for output, status, error in ((b"report", 0, NoOverlappingSample),
                                      (b"drift", 0, ValueError), (b"report", 1, ValueError)):
            def spawn(*_args, **_options):
                child = Mock(stdout=pipe_output(output))
                child.poll.return_value = status
                child.wait.return_value = status
                return child

            with patch("parallel_memory.subprocess.Popen", side_effect=spawn), self.assertRaises(error) as failure:
                observe("unused", cases)
            self.assertIs(type(failure.exception), error)

    def test_counts_only_full_rss_and_proportional_totals(self):
        data = "abc [rollup]\nRss: 20 kB\nPss: 12 kB\nPss_Anon: 10 kB\nPss_File: 2 kB\n"
        self.assertEqual(rollup(data), (20, 12))
        for bad in ("", data * 2, data.replace("12", "21"), data.replace("12", "0"),
                    data.replace("12", "１"), data.replace("20", "-1"), data.replace("kB", "B"),
                    data.replace("Pss:", "Pss_File:"), data.replace("Rss:", "RssAnon:")):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                rollup(bad)


class Mixed(unittest.TestCase):
    def test_distinct_manager_ownership_even_in_same_directory(self):
        import json
        from copy import deepcopy
        from parallel_memory import mixed_case

        rows = [("npm", "npm", "package.json"), ("bundler", "rubygems", "Gemfile"),
                ("cargo", "crate", "Cargo.toml"), ("dockerfile", "docker", "Dockerfile")]
        for colocated in (True, False):
            data, audit = mixed_case(4, colocated)
            files = sorted(json.loads(data)["files"])
            jobs = []
            for i, (manager, source, filename) in enumerate(rows, 1):
                directory = "jobs/0" if colocated else "jobs/0/" + manager
                dep = dict(manager=manager, datasource=source, current="1.0.0",
                           file=directory + "/" + filename, name="widget")
                jobs.append(dict(manager=manager, workspace=directory,
                                 updates=[dict(dep=dep, next=f"1.{i}.0")]))
            group = dict(name="shared", checked_files=files, jobs=jobs)
            original = dict(schema=1, warnings=[], dependencies=4, groups=[group])
            audit(json.dumps(original).encode(), 4)
            for change in ("target", "duplicate", "missing", "cross", "directory"):
                bad = deepcopy(original)
                batch = bad["groups"][0]["jobs"]
                if change == "target":
                    batch[0]["updates"][0]["next"] = "1.2.0"
                elif change == "duplicate":
                    batch[1] = batch[0]
                elif change == "missing":
                    batch.pop()
                elif change == "cross":
                    batch[1]["updates"] = batch[0]["updates"]
                else:
                    batch[1]["workspace"] = "jobs/1"
                with self.subTest(change=change, colocated=colocated), self.assertRaises(ValueError):
                    audit(json.dumps(bad).encode(), 4)
        for count in (0, 3, 5):
            with self.assertRaises(ValueError):
                mixed_case(count, True)


class WorkspaceProfiles(unittest.TestCase):
    def test_sampler_cleans_up_partially_launched_children(self):
        from unittest.mock import Mock, patch
        from parallel_memory import observe

        child = Mock(stdout=pipe_output(b""))
        child.poll.return_value = None
        with patch("parallel_memory.subprocess.Popen", side_effect=[child, OSError("launch failed")]), \
                self.assertRaisesRegex(OSError, "launch failed"):
            observe("unused", [(b"input", b"digest")] * 4)
        child.kill.assert_called_once_with()
        child.wait.assert_called_once_with()

    def test_all_four_serial_audits_precede_the_shared_sweep(self):
        import hashlib
        import json
        import sys
        from unittest.mock import patch
        import parallel_memory as memory

        profiles = ("mixed-internal", "wide", "unnamed", "dense")
        rows = {name: (name.encode(), i, i * 3) for i, name in enumerate(profiles, 1)}

        def run(binary, source, *, output_limit):
            self.assertEqual(output_limit, memory.OUTPUT_LIMIT)
            source.seek(0)
            name = source.read().decode()
            return {}, json.dumps({"profile": name}).encode()

        def digest(name):
            return hashlib.sha256(json.dumps({"profile": name}).encode()).digest()

        with patch.object(memory, "ownership", side_effect=rows.__getitem__), \
                patch.object(memory, "run_plan", side_effect=run), \
                patch.object(memory, "check_ownership") as check, \
                patch.object(memory, "observe", return_value={"simultaneous_plans": 4}) as observe:
            result = memory.measure_workspaces(sys.executable)
            self.assertEqual(result, {"workload": "workspace", "simultaneous_plans": 4,
                                      "declarations": {name: rows[name][2] for name in profiles}})
            self.assertEqual([call.args[1:] for call in check.call_args_list],
                             [(name, *rows[name][1:]) for name in profiles])
            self.assertEqual(observe.call_args.args[1], [(name.encode(), digest(name)) for name in profiles])
            observe.reset_mock()
            check.side_effect = [None, None, None, ValueError("drift")]
            with self.assertRaises(ValueError):
                memory.measure_workspaces(sys.executable)
            observe.assert_not_called()

    def test_incomplete_cases_cannot_spawn(self):
        from parallel_memory import audited, observe
        from unittest.mock import patch
        with patch("parallel_memory.subprocess.Popen") as spawn:
            for size in (0, 3, 5):
                with self.assertRaises(ValueError):
                    observe("unused", [(b"", b"")] * size)
            with self.assertRaises(ValueError):
                audited("unused", b"", lambda _: None)
            spawn.assert_not_called()

    def test_existing_workloads_preserve_order_and_count(self):
        import sys
        from unittest.mock import patch
        import parallel_memory as memory

        for mixed in (False, True):
            with patch.object(memory, "audited", side_effect=[("first", 1), ("second", 2)]) as audit, \
                    patch.object(memory, "observe", return_value={"simultaneous_plans": 4}) as observe:
                result = memory.measure(sys.executable, 4, mixed=mixed)
                self.assertEqual(result, {"updates_per_plan": 4, "simultaneous_plans": 4})
                self.assertEqual(audit.call_count, 2)
                self.assertEqual(observe.call_args.args[1], [("first", 1), ("second", 2)] * 2)

class SampledCost(unittest.TestCase):
    def test_integrates_only_consecutive_same_population_intervals(self):
        from parallel_memory import MAX_SAMPLE_GAP_NS, SampleCost

        gib_kib = 1 << 20  # One GiB in KiB.
        cost = SampleCost()
        cost.sample(0, (1, 2), gib_kib, gib_kib // 2)
        cost.sample(10_000_000, (1, 2), 2 * gib_kib, gib_kib)
        # A changed active set is not attributed to the previous width.
        cost.sample(20_000_000, (1,), gib_kib, gib_kib // 2)
        cost.sample(30_000_000, (1,), gib_kib, gib_kib // 2)
        cost.gap()
        cost.sample(40_000_000, (1,), gib_kib, gib_kib // 2)
        cost.sample(40_000_000 + MAX_SAMPLE_GAP_NS + 1, (1,), gib_kib, gib_kib // 2)
        result = cost.report(1_000_000_000, 4)
        self.assertEqual(result["sampled_intervals"], 2)
        self.assertEqual(result["sampled_window_ns"], 20_000_000)
        self.assertAlmostEqual(result["sampled_rss_gib_seconds"], 0.025)
        self.assertAlmostEqual(result["sampled_pss_gib_seconds"], 0.0125)
        self.assertEqual(result["throughput_plans_per_second"], 4)

    def test_no_interval_is_unknown_and_clock_regression_is_rejected(self):
        from parallel_memory import SampleCost

        cost = SampleCost()
        cost.sample(1, (1,), 100, 50)
        result = cost.report(1_000_000, 4)
        self.assertIsNone(result["sampled_rss_gib_seconds"])
        self.assertIsNone(result["sampled_pss_gib_seconds"])
        self.assertEqual(result["sampled_window_ns"], 0)
        with self.assertRaisesRegex(ValueError, "nonincreasing"):
            cost.sample(1, (1,), 100, 50)
        with self.assertRaisesRegex(ValueError, "duration"):
            cost.report(0, 4)

    def test_no_overlap_retains_verified_throughput_only(self):
        import hashlib
        from unittest.mock import Mock, patch
        from parallel_memory import observe_usage

        cases = [(b"input", hashlib.sha256(b"report").digest())]*4

        def spawn(*_args, **_kwargs):
            child = Mock(stdout=pipe_output(b"report"))
            child.poll.return_value = 0
            child.wait.return_value = 0
            return child

        with patch("parallel_memory.subprocess.Popen", side_effect=spawn):
            result = observe_usage("unused", cases)
        self.assertEqual(result["by_active_count"], {})
        self.assertIsNone(result["sampled_cost"]["sampled_pss_gib_seconds"])
        self.assertGreater(result["sampled_cost"]["throughput_plans_per_second"], 0)
        self.assertEqual(result["sampled_cost"]["verified_plans"], 4)
