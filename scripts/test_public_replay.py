"""Exercise the offline driver without running any external executable."""
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

import public_replay as replay


class PublicReplay(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.binary = self.root / "cli"
        self.helper = self.root / "helper"
        for path in [self.binary, self.helper]:
            path.write_bytes(path.name.encode())
            path.chmod(0o700)
        self.args = ["public_replay.py", "--binary", str(self.binary), "--actions-helper", str(self.helper)]
        for name in ("corpus", "npm-corpus", "renovate-root"):
            path = self.root / name
            path.mkdir()
            self.args.extend(["--" + name, str(path)])
        mocked = patch.object(replay.shutil, "which", return_value="/usr/bin/node")
        mocked.start()
        self.addCleanup(mocked.stop)

    def invoke(self, side_effect):
        out, err = io.StringIO(), io.StringIO()
        with patch("sys.argv", self.args), contextlib.redirect_stdout(out), contextlib.redirect_stderr(err), \
                patch.object(replay, "run_stage", side_effect=side_effect) as run:
            result = replay.main()
        for text in (out.getvalue(), err.getvalue()):
            self.assertNotIn(str(self.root), text)
            self.assertNotIn("private diagnostic", text)
        return result, json.loads(out.getvalue()) if out.getvalue() else None, run

    def test_all_stages_share_frozen_bytes_and_never_request_live_inputs(self):
        seen = set()

        def success(argv, **options):
            self.assertFalse({"--live", "--refresh"} & set(argv))
            self.assertEqual(options["cwd"], replay.ROOT)
            self.assertEqual(options["stdout"], subprocess.DEVNULL)
            self.assertEqual(options["stderr"], subprocess.DEVNULL)
            self.assertNotIn("GITHUB_TOKEN", options["env"])
            self.assertTrue(Path(argv[4]).is_file())
            if "--binary" in argv:
                copied = argv[argv.index("--binary") + 1]
                self.assertNotEqual(copied, self.binary)
                self.assertEqual(copied.read_bytes(), b"cli")
                seen.add(copied)
                self.binary.write_bytes(b"replacement")
            if Path(argv[4]).name == "public_go_sums.py":
                self.assertEqual(argv[5], (self.root / "corpus").resolve())
                self.assertEqual(argv[6], "--binary")
                self.assertEqual(argv[8:], ["--reference", (self.root / "renovate-root").resolve()])
            if Path(argv[4]).name == "public_ruby_lock.py":
                self.assertEqual(argv[argv.index("--reference") + 1], (self.root / "renovate-root").resolve())
            if Path(argv[4]).name == "public_npm_graph.py":
                self.assertIn("--peer-history", argv)
                self.assertEqual(argv[argv.index("--reference") + 1], (self.root / "renovate-root").resolve())
            if Path(argv[4]).name in ("public_yarn_pins.py", "cargo_graph_oracle.py"):
                self.assertEqual(argv[5], (self.root / "corpus").resolve())
                self.assertEqual(argv[argv.index("--root") + 1], (self.root / "renovate-root").resolve())
            self.assertEqual("--check-versioning" in argv, Path(argv[4]).name == "cargo_graph_oracle.py")
            self.assertEqual("--helper" in argv, Path(argv[4]).name == "public_actions_history.py")
            if Path(argv[4]).name == "public_lifecycle.py":
                self.assertEqual(argv[5:], ["--binary", copied])
            if "--helper" in argv:
                self.assertEqual(argv[5:9], [(self.root / "corpus").resolve(), "--binary", copied, "--helper"])
                helper = argv[argv.index("--helper") + 1]
                self.assertNotEqual(helper, self.helper)
                self.assertEqual(helper.read_bytes(), b"helper")
            return subprocess.CompletedProcess(argv, 0)

        status, report, run = self.invoke(success)
        self.assertEqual(status, 0)
        self.assertEqual(report["binary_sha256"], hashlib.sha256(b"cli").hexdigest())
        self.assertEqual(set(report), {"schema", "binary_sha256", "helper_sha256", "stages", "failures", "passed"})
        self.assertEqual(report["schema"], 1)
        self.assertEqual(report["passed"], 27)
        self.assertEqual(report["failures"], {})
        self.assertEqual(run.call_count, report["passed"])
        self.assertEqual(len(report["stages"]), report["passed"])
        self.assertEqual(set(report["stages"]), {
            "public_corpus", "public_grouping", "public_custom", "public_history", "public_history_npm",
            "public_docker_history", "public_cargo_locks", "public_ruby_lock", "public_npm_locks",
            "public_bun_graph", "public_yarn_graph", "homebrew_replay", "go_sums", "actions", "shadow",
            "best_practices", "custom_manager", "yarn_pins", "pnpm_pins", "lifecycle", "cargo_graph",
            "npm_graph", "npm_both", "npm_installed", "branches_sha1", "branches_sha256", "performance",
        })
        self.assertEqual(sum(Path(call.args[0][4]).name == "cargo_graph_oracle.py"
                             for call in run.call_args_list), 1)
        self.assertEqual([("--pnpm" in call.args[0]) for call in run.call_args_list
                          if Path(call.args[0][4]).name == "public_yarn_pins.py"], [False, True])
        self.assertEqual(len(seen), 1)
        self.assertFalse(seen.pop().exists())

    def test_timeout_does_not_hide_later_results_or_report_argv(self):
        def run(argv, **options):
            if Path(argv[4]).name == "public_custom.py":
                raise subprocess.TimeoutExpired(["private diagnostic"], replay.STAGE_SECONDS)
            return subprocess.CompletedProcess(argv, 0)

        status, report, calls = self.invoke(run)
        self.assertEqual(status, 1)
        self.assertEqual(report["failures"], {"public_custom": {"timeout_seconds": 600}})
        self.assertEqual(report["stages"]["performance"], "passed")
        self.assertEqual(report["passed"], calls.call_count - 1)

    def test_deadline_kills_the_stage_group_and_reaps_the_driver(self):
        with patch.object(subprocess, "Popen") as start, patch.object(replay.os, "killpg") as kill:
            child = start.return_value.__enter__.return_value
            child.pid = 123
            child.wait.side_effect = [subprocess.TimeoutExpired(["test"], 600), -9]
            with self.assertRaises(subprocess.TimeoutExpired):
                replay.run_stage(["test"], env={})
            start.assert_called_once_with(["test"], env={}, start_new_session=True)
            kill.assert_called_once_with(123, replay.signal.SIGKILL)
            self.assertEqual(child.wait.call_count, 2)
            child.wait.assert_any_call(timeout=600)
            child.wait.assert_called_with()

    @unittest.skipUnless(sys.platform == "linux", "Linux process group accounting")
    def test_term_stops_active_group_and_removes_scratch_without_partial_report(self):
        fixture = self.root / "drivers"
        fixture.mkdir()
        scripts = fixture / "scripts"
        scripts.mkdir()
        ready = self.root / "ready"
        later = self.root / "later"
        (scripts / "hold.py").write_text("""
import json, os, subprocess, sys
from pathlib import Path
child = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(60)"])
ready = Path(sys.argv[1])
temporary = ready.with_suffix(".tmp")
temporary.write_text(json.dumps([os.getpid(), child.pid, os.environ["TMPDIR"]]))
temporary.rename(ready)
child.wait()
""")
        (scripts / "later.py").write_text("from pathlib import Path\nimport sys\nPath(sys.argv[1]).touch()\n")
        driver = """
from pathlib import Path
import public_replay
import sys
public_replay.ROOT = Path(sys.argv[1])
ready, later = sys.argv[2:4]
public_replay.shutil.which = lambda name: "/usr/bin/node"
public_replay.stages = lambda *args: [("hold", "hold", (ready,)), ("later", "later", (later,))]
sys.argv = ["public_replay.py", *sys.argv[4:]]
raise SystemExit(public_replay.main())
"""
        env = {**os.environ, "PYTHONPATH": str(Path(replay.__file__).parent)}
        process = subprocess.Popen([sys.executable, "-B", "-c", driver, str(fixture), str(ready), str(later),
                                    *self.args[1:]], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        stage = nested = None
        try:
            deadline = time.monotonic() + 10
            while not ready.exists() and process.poll() is None and time.monotonic() < deadline:
                time.sleep(0.02)
            self.assertTrue(ready.is_file())
            stage, nested, scratch = json.loads(ready.read_bytes())
            process.send_signal(signal.SIGTERM)
            out, err = process.communicate(timeout=10)
            self.assertEqual(process.returncode, 128 + signal.SIGTERM)
            self.assertEqual(out, b"")
            self.assertEqual(err, b"Public replay interrupted\n")
            self.assertFalse(Path(scratch).exists())
            self.assertFalse(later.exists())
            self.assertFalse(Path(f"/proc/{stage}").exists())
            nested_stat = Path(f"/proc/{nested}/stat")
            deadline = time.monotonic() + 5
            while time.monotonic() < deadline:
                try:
                    if nested_stat.read_text().rsplit(")", 1)[1].split()[0] == "Z":
                        break
                except FileNotFoundError:
                    break
                time.sleep(0.02)
            else:
                self.fail("the nested replay command remained alive")
        finally:
            if process.poll() is None:
                process.kill()
            process.communicate(timeout=5)
            if stage is not None and Path(f"/proc/{stage}").exists():
                try:
                    os.killpg(stage, signal.SIGKILL)
                except ProcessLookupError:
                    pass

    def test_empty_or_duplicate_plans_never_dispatch(self):
        for plan in ([], [("actions", "public_actions_history", ()), ("actions", "public_lifecycle", ())]):
            with patch.object(replay, "stages", return_value=plan):
                status, report, run = self.invoke(None)
                self.assertEqual(status, 2)
                self.assertIsNone(report)
                run.assert_not_called()

    def test_historical_action_and_lifecycle_failures_are_distinguishable(self):
        for label, script in (("actions", "public_actions_history.py"), ("lifecycle", "public_lifecycle.py")):
            def failed(argv, **options):
                code = 1 if Path(argv[4]).name == script else 0
                return subprocess.CompletedProcess(argv, code, stderr=b"private diagnostic")

            status, report, _ = self.invoke(failed)
            self.assertEqual(status, 1)
            self.assertEqual(report["failures"], {label: {"exit_code": 1}})
            self.assertEqual(report["stages"][label], "failed")
            self.assertEqual(report["stages"]["performance"], "passed")
            self.assertEqual(report["passed"], 26)

    def test_stage_errors_do_not_hide_later_results(self):
        def failed(argv, **options):
            if "--locked-only" in argv:
                return subprocess.CompletedProcess(argv, 1, stderr=b"private diagnostic")
            if Path(argv[4]).name == "public_custom.py":
                raise OSError("private diagnostic")
            if Path(argv[4]).name == "public_shadow.py":
                return subprocess.CompletedProcess(argv, -9)
            if Path(argv[4]).name == "cargo_graph_oracle.py":
                return subprocess.CompletedProcess(argv, 3)
            return subprocess.CompletedProcess(argv, 0)

        status, report, _ = self.invoke(failed)
        self.assertEqual(status, 1)
        self.assertEqual(report["passed"], 23)
        self.assertEqual({name for name, state in report["stages"].items() if state == "failed"},
                         {"npm_installed", "public_custom", "shadow", "cargo_graph"})
        self.assertEqual(report["stages"]["performance"], "passed")
        self.assertEqual(report["failures"], {
            "npm_installed": {"exit_code": 1},
            "public_custom": {"driver_error": True},
            "shadow": {"signal": 9},
            "cargo_graph": {"exit_code": 3},
        })

    def test_child_exit_codes_do_not_change_the_driver_exit_code(self):
        def failed(argv, **options):
            code = 2 if "--locked-only" in argv else 137 if "--branches" in argv else 0
            return subprocess.CompletedProcess(argv, code, stdout=b"private diagnostic")

        status, report, _ = self.invoke(failed)
        self.assertEqual(status, 1)
        self.assertEqual(report["failures"], {
            "npm_installed": {"exit_code": 2},
            "npm_graph": {"exit_code": 137},
        })

    def test_missing_input_prevents_any_stage(self):
        self.helper.unlink()
        status, report, run = self.invoke(None)
        self.assertEqual(status, 2)
        self.assertIsNone(report)
        run.assert_not_called()

    def test_both_executable_approvals_must_match_before_dispatch(self):
        binary = ["--binary-sha256", hashlib.sha256(b"cli").hexdigest()]
        helper = ["--actions-helper-sha256", hashlib.sha256(b"helper").hexdigest()]
        original = self.args
        for options in (binary, helper, [binary[0], "0" * 64, *helper],
                        [*binary, helper[0], "private diagnostic"]):
            self.args = original + options
            status, report, run = self.invoke(None)
            self.assertEqual(status, 2)
            self.assertIsNone(report)
            run.assert_not_called()
        self.args = original + binary + helper
        status, report, run = self.invoke(lambda argv, **kw: subprocess.CompletedProcess(argv, 0))
        self.assertEqual(status, 0)
        self.assertEqual(report["passed"], run.call_count)
        self.assertEqual(report["helper_sha256"], helper[1])

    def test_modified_copy_is_rejected_before_first_stage_even_without_pins(self):
        copy = replay.shutil.copyfile

        def changed(src, dest):
            copy(src, dest)
            if src == self.helper:
                dest.write_bytes(b"unexpected")

        with patch.object(replay.shutil, "copyfile", side_effect=changed):
            status, report, run = self.invoke(None)
        self.assertEqual(status, 2)
        self.assertIsNone(report)
        run.assert_not_called()

    def test_modified_scratch_executable_invalidates_report(self):
        def changed(argv, **options):
            if "--helper" in argv:
                path = argv[argv.index("--helper") + 1]
                path.chmod(0o700)
                path.write_bytes(b"unexpected")
            return subprocess.CompletedProcess(argv, 0)
        status, report, _ = self.invoke(changed)
        self.assertEqual(status, 2)
        self.assertIsNone(report)


if __name__ == "__main__":
    unittest.main()


class FailureSummary(unittest.TestCase):
    def report(self):
        names = [name for name, _, _ in replay.stages(None, None, None, None, None)]
        failures = {
            names[0]: {"exit_code": 1},
            names[2]: {"driver_error": True},
            names[-2]: {"timeout_seconds": replay.STAGE_SECONDS},
            names[-1]: {"signal": 9},
        }
        return {"schema": 1, "binary_sha256": "a" * 64, "helper_sha256": "b" * 64,
                "stages": {name: "failed" if name in failures else "passed" for name in names},
                "failures": failures, "passed": len(names) - len(failures)}

    def test_fixed_failed_stage_projection(self):
        report = self.report()
        self.assertEqual(replay.failure_summary(json.dumps(report).encode()), [
            "1 public_corpus exit 1", "3 public_custom driver 1",
            "26 branches_sha256 timeout 600", "27 performance signal 9",
        ])

    def test_rejects_complete_result_before_printing_any_summary(self):
        mutations = [
            lambda r: r.update(private="not allowed"),
            lambda r: r.update(binary_sha256="private"),
            lambda r: r.update(passed=True),
            lambda r: r.update(passed=0),
            lambda r: r["failures"].update(public_corpus={"exit_code": True}),
            lambda r: r["failures"].update(public_corpus={"exit_code": 1, "private": "no"}),
            lambda r: r["failures"].update(private={"exit_code": 2}),
            lambda r: r["failures"].pop("performance"),
            lambda r: r["stages"].update(public_corpus="passed"),
            lambda r: r["failures"].update(branches_sha256={"timeout_seconds": 1}),
        ]
        for mutation in mutations:
            report = self.report()
            mutation(report)
            with self.subTest(report=report), self.assertRaises(ValueError):
                replay.failure_summary(json.dumps(report).encode())
        valid = json.dumps(self.report()).encode()
        for raw in [b'{"schema":1,' + valid[1:], valid + b"\nprivate-value",
                    b" " * (replay.SUMMARY_LIMIT + 1)]:
            with self.assertRaises(ValueError):
                replay.failure_summary(raw)
