"""Fast Git scale driver checks without running Git or a candidate build."""
import contextlib
import io
import json
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import Mock, patch

import git_scale as scale


class GitScale(unittest.TestCase):
    def test_limits_and_clean_environment(self):
        with patch.dict(os.environ, {"GITHUB_TOKEN": "private", "GIT_DIR": "unexpected"}), \
                patch.object(scale.shutil, "which", return_value="/bin/git"):
            env = scale.environment(Path("empty"))
        self.assertNotIn("GITHUB_TOKEN", env)
        self.assertNotIn("GIT_DIR", env)
        self.assertEqual(env["GIT_CONFIG_GLOBAL"], os.devnull)
        self.assertEqual(env["GIT_TERMINAL_PROMPT"], "0")
        for fmt, n, runs in (("other", 1, 1), ("sha1", 0, 1), ("sha1", 257, 1),
                             ("sha256", 1, 0), ("sha1", 1, 26)):
            with self.assertRaises(ValueError):
                scale.trial({}, fmt, n, runs)

    def test_workspace_fixture_limits_and_disjoint_owners(self):
        for count in (-1, scale.MAX_WORKSPACES + 1):
            with self.assertRaises(ValueError):
                scale.trial({}, "sha1", 1, 1, workspaces=count)
        fixtures = dict(scale.workspace_entries(2, 3))
        self.assertEqual(len(fixtures), 22)
        self.assertEqual(fixtures["tree/0000/package.json"], b"{}\n")
        self.assertIn("tree/0001/app/package-lock.json", fixtures)
        self.assertIn("tree/0001-extra/pnpm-workspace.yaml", fixtures)
        self.assertNotIn("tree/0001/app/package.json", fixtures)
        paths = scale.workspace_entries(256, scale.MAX_WORKSPACES)
        self.assertLess(sum(len(path.encode()) + 1 for path, _ in paths) + 256 * 32, 8 << 20)

    def test_workspace_modes_distinguish_known_owner_and_actual_pair(self):
        fixture = dict(scale.workspace_entries(2, 3, known_owner=False))
        self.assertEqual(len(fixture), 20)
        self.assertNotIn("tree/0001/app/package-lock.json", fixture)
        self.assertIn("tree/0001-extra/pnpm-lock.yaml", fixture)
        old, new = scale.paired_fixture()
        self.assertNotEqual(old["package.json"], new["package.json"])
        self.assertNotEqual(old["package-lock.json"], new["package-lock.json"])
        known = dict(scale.workspace_entries(2, 3, lock=old["package-lock.json"].encode()))
        self.assertEqual(known["tree/0001/app/package-lock.json"], old["package-lock.json"].encode())
        for kwargs in ({"workspaces": 0, "workspace_mode": "pending"},
                       {"workspaces": 0, "workspace_mode": "paired"},
                       {"workspaces": 1, "workspace_mode": "unknown"}):
            with self.assertRaises(ValueError):
                scale.trial({}, "sha1", 1, 1, **kwargs)
        with self.assertRaises(ValueError):
            scale.trial({}, "sha1", 129, 1, workspaces=1, workspace_mode="paired")

    def test_pending_hold_exact_diagnostic_and_balanced_timing(self):
        status = Mock(returncode=1, stdout=b"", stderr=scale.PENDING_NODE_LOCK)
        invoke = Mock(return_value=status)
        ticks = [0, 900, 0, 800, 0, 1, 0, 3, 0, 5, 0, 3]
        with patch.object(scale, "perf_counter_ns", side_effect=[x * 1000000 for x in ticks]):
            report = scale.measure_hold(invoke, {"baseline": "a", "candidate": "b"},
                                        ["stage-check"], 2)
        self.assertEqual(report["returncode"], 1)
        self.assertEqual(report["median_ms"], {"baseline": 2, "candidate": 4})
        self.assertEqual([c.args[0] for c in invoke.call_args_list], list("ababba"))
        for result in (Mock(returncode=0, stdout=b"", stderr=scale.PENDING_NODE_LOCK),
                       Mock(returncode=1, stdout=b"unexpected", stderr=scale.PENDING_NODE_LOCK),
                       Mock(returncode=1, stdout=b"", stderr=b"other"),
                       Mock(returncode=2, stdout=b"", stderr=scale.PENDING_NODE_LOCK)):
            with self.assertRaises(ValueError):
                scale.measure_hold(Mock(return_value=result), {"candidate": "b"}, ["stage-check"], 1)

    def test_companions_use_one_index_write_and_deduplicated_objects(self):
        invoke = Mock(return_value=b"a" * 64 + b"\n")
        scale.add_companions(invoke, 2, 4)
        *objects, index = invoke.call_args_list
        self.assertEqual(len(objects), len({data for _, data in scale.workspace_entries(2, 4)}))
        self.assertEqual(index.args, ("git", "update-index", "-z", "--index-info"))
        self.assertEqual(index.kwargs["data"].count(b"\0"), 28)

    def test_alternating_order_warmup_and_identical_bytes(self):
        invoke = Mock(return_value=b'{"files":1}')
        times = [0, 900, 0, 800, 0, 1, 0, 3, 0, 5, 0, 3]
        with patch.object(scale, "perf_counter_ns", side_effect=[x * 1000000 for x in times]):
            report = scale.measure(invoke, {"baseline": "a", "candidate": "b"},
                                   ["stage-check"], {"files": 1}, 2)
        self.assertEqual(report["median_ms"], {"baseline": 2, "candidate": 4})
        self.assertEqual([c.args[0] for c in invoke.call_args_list], list("ababba"))
        self.assertEqual(len(report["sha256"]), 64)

    def test_changed_semantics_duplicate_keys_or_serialization_fail(self):
        for second in (b'{"files":true}', b'{"files":2}', b'{"files":1,"files":1}',
                       b'{"files": 1}', b'{"files":1,"other":1}', b'bad'):
            invoke = Mock(side_effect=[b'{"files":1}', second])
            with self.subTest(second=second), self.assertRaises(ValueError):
                scale.measure(invoke, {"candidate": "one"}, ["stage-check"], {"files": 1}, 1)

    def test_modes_and_redaction(self):
        for paired in (True, False):
            args = ["git_scale.py", "--binary", sys.executable]
            if paired:
                args += ["--baseline", sys.executable]
            output, errors = io.StringIO(), io.StringIO()
            with patch.object(sys, "argv", args), contextlib.redirect_stdout(output), \
                    contextlib.redirect_stderr(errors), patch.object(scale, "trial", return_value={}) as run:
                scale.main()
                self.assertEqual(set(json.loads(output.getvalue())["results"]), {"sha1", "sha256"})
                self.assertEqual("baseline" in run.call_args.args[0], paired)
                run.side_effect = ValueError("private")
                with self.assertRaises(SystemExit):
                    scale.main()
            self.assertNotIn("private", errors.getvalue())
            self.assertNotIn(sys.executable, output.getvalue() + errors.getvalue())
