"""Exercise branch rehearsal against real disposable Git refs and an offline CLI double."""
import contextlib
import io
import json
from pathlib import Path
import shlex
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import public_branches as branches

RUN = subprocess.run
CLI = "offline-renovo"
FILES = {"package.json": '{"dependencies":{"demo":"1.2.3"}}\n',
         "renovate.json5": "unused configuration"}
UPDATED = FILES["package.json"].replace("1.2.3", "1.2.4")
LOCKED_FILES = {**FILES, "yarn.lock": "# fixed offline lock\n"}
PENDING = {"lock": "yarn.lock", "groups": 1}


class PublicBranches(unittest.TestCase):
    def setUp(self):
        self.mode = "normal"
        self.calls = []
        self.deletions = []
        self.tip = None
        self.link = None
        self.workdir = None
        self.dual = False
        self.runner = patch.object(branches.subprocess, "run", side_effect=self.dispatch)
        self.runner.start()
        self.addCleanup(self.runner.stop)

    def dispatch(self, argv, **options):
        root = options["cwd"]
        self.workdir = root
        if argv[0] == "git":
            self.assertNotIn(argv[1], ("fetch", "clone", "push", "pull"))
            result = RUN(argv, **options)
            if argv[1:3] == ("update-ref", "--no-deref"):
                self.dual = argv[3] != "-d"
            if argv[1] == "symbolic-ref":
                if argv[2] == "--delete":
                    self.link = None
                elif argv[2] != "--no-recurse":
                    self.link = (argv[2], argv[3])
            if argv[1:3] == ("update-ref", "-d"):
                self.deletions.append((argv[3], argv[4], result.returncode))
                if self.mode == "stale-delete-accepted":
                    return subprocess.CompletedProcess(argv, 0, b"")
            return result

        self.assertEqual(argv[0], CLI)
        if argv[1] not in ("stage-check", "withdraw-local", "restore-local"):
            self.assertNotIn("renovate.json5", json.loads(options["input"])["files"])
        command = argv[1]
        self.calls.append(command)
        if self.dual:
            if self.mode == "accept-dual-" + command:
                return subprocess.CompletedProcess(argv, 0, b"{}")
            reason = (b"remote state differs from approval" if command == "stage-check"
                      else b"conflicting candidate or recovery ref")
            return subprocess.CompletedProcess(argv, 1, b"", b"renovo: " + reason + b"\n")
        if command == "extract":
            response = [{"name": "demo", "datasource": "npm", "manager": "npm", "current": "1.2.3"}]
        elif command == "plan":
            self.assertEqual(json.loads(options["input"])["releases"], {"npm:demo": ["1.2.3", "1.2.4"]})
            response = {"warnings": ["held"] if self.mode == "warning" else [],
                        "groups": [] if self.mode == "idle" else [{"name": "demo", "checked_files": ["package.json"]}]}
        elif command == "stage-check":
            self.assertEqual(argv[2], self.base)
            self.assertEqual(argv[4], self.tip)
            self.assertFalse(options["input"])
            if (root / "yarn.lock").exists() and self.mode != "pending-stage-accepted":
                reason = b"wrong\n" if self.mode == "pending-stage-wrong" else branches.NODE_STAGE_HOLD
                if self.mode == "pending-stage-ref-drift":
                    RUN(["git", "update-ref", "refs/heads/extra", self.tip], cwd=root, env=options["env"], check=True)
                return subprocess.CompletedProcess(argv, 1, b"", reason)
            if ((self.calls.count("stage-check") == 2 and self.mode != "held-stage")
                    or (self.link and self.mode != "symbolic-stage")):
                reason = b"renovo: remote state differs from approval\n"
                return subprocess.CompletedProcess(argv, 1, b"", reason)
            if self.calls.count("stage-check") == 4 and self.mode == "restored-drift":
                return subprocess.CompletedProcess(argv, 0, b"{}")
            response = dict(revision=self.base, tree=argv[3], commit=self.tip,
                            files=2 if self.mode == "extra-file" else 1)
        elif command in ("withdraw-local", "restore-local"):
            restore = command == "restore-local"
            self.assertEqual(argv[2], self.base)
            self.assertEqual(argv[4], self.tip)
            source = "refs/heads/renovo/demo"
            destination = f"refs/renovo/recovery/{self.base}/{argv[3]}"
            if restore:
                source, destination = destination, source
                if (root / "yarn.lock").exists() and self.mode != "pending-restore-accepted":
                    if self.mode == "pending-restore-ref-drift":
                        RUN(["git", "update-ref", destination, self.tip], cwd=root, env=options["env"], check=True)
                    reason = b"wrong\n" if self.mode == "pending-restore-wrong" else branches.NODE_STAGE_HOLD
                    return subprocess.CompletedProcess(argv, 1, b"", reason)
            if self.mode != "no-move":
                RUN(["git", "update-ref", destination, self.tip], cwd=root, env=options["env"], check=True)
                RUN(["git", "update-ref", "-d", source, self.tip], cwd=root, env=options["env"], check=True)
            response = {"restored": restore, "commit": self.tip}
        elif command == "patch":
            if self.mode == "patch-failure":
                return subprocess.CompletedProcess(argv, 1, b"")
            response = {"package.json": "unexpected" if self.mode == "wrong-patch" else UPDATED}
        else:
            self.assertEqual(argv[1:3], ("branch", "demo"))
            base = argv[3]
            self.assertEqual(base, json.loads(options["input"])["revision"])
            if self.calls.count("branch") == 3 and (root / "yarn.lock").exists():
                return subprocess.CompletedProcess(argv, 1, b"", b"renovo: conflicting candidate or recovery ref\n")
            if self.calls.count("branch") == 3 and self.mode != "claimed-diverged":
                if self.mode == "wrong-rejection":
                    return subprocess.CompletedProcess(argv, 1, b"", b"other failure")
                if self.mode == "rewrote-diverged":
                    RUN(["git", "update-ref", "refs/heads/renovo/demo", self.tip],
                        cwd=root, env=options["env"], check=True, timeout=10)
                return subprocess.CompletedProcess(argv, 1, b"", b"renovo: branch diverged\n")
            if self.calls.count("branch") == 4 and self.mode != "ignore-hold":
                diagnostic = b"other failure" if self.mode == "wrong-hold" else b"renovo: conflicting candidate or recovery ref\n"
                return subprocess.CompletedProcess(argv, 1, b"", diagnostic)
            if self.link:
                slot, target = self.link
                kind = "candidate" if slot.startswith("refs/heads/") else "recovery"
                if self.mode == "forwarded" and kind == "candidate":
                    RUN(["git", "update-ref", target, self.tip], cwd=root, env=options["env"], check=True)
                if self.mode == "retargeted":
                    RUN(["git", "symbolic-ref", slot, "refs/heads/other"],
                        cwd=root, env=options["env"], check=True)
                if self.mode != "ignore-" + kind:
                    diagnostic = b"renovo: symbolic or unreadable candidate ref\n"
                    return subprocess.CompletedProcess(argv, 1, b"", diagnostic)
            created = self.tip is None
            if created:
                self.base = base
                self.tip = self.create_ref(root, options["env"], base)
            if self.mode == "checkout-mutated":
                (root / "package.json").write_text(UPDATED)
            response = {"created": created or self.mode == "second-creation",
                        "commit": base if self.mode == "replay-drift" and not created else self.tip,
                        "branch": "renovo/demo"}
        return subprocess.CompletedProcess(argv, 0, json.dumps(response).encode())

    @staticmethod
    def create_ref(root, env, base):
        def git(*args, data=""):
            result = RUN(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                          *args], cwd=root, env=env, capture_output=True, check=True, timeout=10,
                         input=data.encode())
            return result.stdout.decode().strip()

        blob = git("hash-object", "-w", "--stdin", data=UPDATED)
        lines = [f"100644 blob {blob}\tpackage.json"]
        for row in git("ls-tree", base).splitlines():
            if row.split("\t", 1)[1] != "package.json":
                lines.append(row)
        tree = git("mktree", data="\n".join(sorted(lines)) + "\n")
        tip = git("commit-tree", tree, "-p", base, "-m", "Fixture")
        git("update-ref", "refs/heads/renovo/demo", tip)
        return tip

    def test_replay_then_compare_and_delete_rollback(self):
        self.assertEqual(branches.trial(CLI, FILES), 1)
        self.assertEqual(self.calls, ["extract", "plan", "patch", "branch", "branch", "stage-check", "branch",
                                      "withdraw-local", "branch", "stage-check", "restore-local",
                                      "withdraw-local", "stage-check", "branch", "restore-local",
                                      "stage-check", "branch", "branch", "stage-check", "branch"])
        stale, raced, actual = self.deletions
        self.assertEqual(raced[:2], ("refs/heads/renovo/demo", self.tip))
        self.assertGreater(raced[2], 0)
        self.assertEqual(stale[:2], ("refs/heads/renovo/demo", self.base))
        self.assertGreater(stale[2], 0)
        self.assertEqual(actual, ("refs/heads/renovo/demo", self.tip, 0))
        self.assertFalse(self.workdir.exists())

    def test_explicit_git_binary_is_used_instead_of_inheriting_its_directory(self):
        with TemporaryDirectory() as directory:
            base = Path(directory)
            marker = base / "used"
            wrapper = base / "pinned executable"
            wrapper.write_text("#!/bin/sh\nprintf x >> " + shlex.quote(str(marker))
                               + '\nexec /usr/bin/git "$@"\n')
            wrapper.chmod(0o700)
            self.assertEqual(branches.trial(CLI, FILES, git_binary=wrapper), 1)
            self.assertGreater(marker.stat().st_size, 0)
            self.assertFalse(self.workdir.exists())

    def test_invalid_git_binary_is_rejected_before_cli_calls(self):
        with TemporaryDirectory() as directory:
            with self.assertRaises(ValueError):
                branches.trial(CLI, FILES, git_binary=Path(directory))
        self.assertFalse(self.calls)

    def test_symbolic_retries_are_rejected_without_retargeting_or_writing(self):
        self.assertEqual(branches.trial(CLI, FILES, "sha256"), 1)
        self.assertEqual(len(self.tip), 64)
        self.assertEqual(self.calls[-3:], ["branch", "stage-check", "branch"])
        self.assertIsNone(self.link)
        self.assertFalse(self.workdir.exists())
        for mode in ("ignore-recovery", "ignore-candidate", "symbolic-stage", "retargeted", "forwarded"):
            with self.subTest(mode=mode):
                self.mode, self.tip, self.link = mode, None, None
                self.calls.clear()
                with self.assertRaises(ValueError):
                    branches.trial(CLI, FILES, "sha256")
                self.assertIsNotNone(self.link)
                self.assertFalse(self.workdir.exists())

    def test_each_operation_must_refuse_two_direct_refs_at_the_same_tip(self):
        for command in ("restore-local", "withdraw-local", "stage-check", "branch"):
            with self.subTest(command=command):
                self.mode = "accept-dual-" + command
                self.tip, self.dual = None, False
                self.calls.clear()
                with self.assertRaises(ValueError):
                    branches.trial(CLI, FILES)
                self.assertTrue(self.dual)
                self.assertEqual(self.calls[-1], command)
                self.assertFalse(self.workdir.exists())

    def test_no_groups_do_not_publish_or_delete(self):
        self.mode = "idle"
        self.assertEqual(branches.trial(CLI, FILES), 0)
        self.assertEqual(self.calls, ["extract", "plan"])
        self.assertFalse(self.deletions)

    def test_failure_discards_the_entire_disposable_repository(self):
        for mode in ("warning", "patch-failure", "second-creation", "replay-drift", "wrong-patch",
                     "stale-delete-accepted", "checkout-mutated", "extra-file",
                     "claimed-diverged", "rewrote-diverged", "wrong-rejection", "ignore-hold", "no-move", "wrong-hold",
                     "held-stage", "restored-drift"):
            with self.subTest(mode=mode):
                self.mode, self.tip = mode, None
                self.calls.clear()
                with self.assertRaises(ValueError):
                    branches.trial(CLI, FILES)
                self.assertFalse(self.workdir.exists())
                if mode in ("warning", "patch-failure"):
                    self.assertNotIn("branch", self.calls)

    def test_known_owner_pending_rehearses_without_restoring(self):
        self.assertEqual(branches.trial(CLI, LOCKED_FILES, node_pending=PENDING), 1)
        self.assertIn("withdraw-local", self.calls)
        self.assertIn("restore-local", self.calls)
        self.assertFalse(self.workdir.exists())

    def test_pending_contract_rejects_false_acceptance_diagnostic_and_mutation(self):
        for mode in ("pending-stage-accepted", "pending-stage-wrong", "pending-stage-ref-drift",
                     "pending-restore-accepted", "pending-restore-wrong", "pending-restore-ref-drift",
                     "no-move"):
            with self.subTest(mode=mode):
                self.mode = mode
                self.tip = None
                self.calls.clear()
                with self.assertRaises(ValueError):
                    branches.trial(CLI, LOCKED_FILES, node_pending=PENDING)
                self.assertFalse(self.workdir.exists())

    def test_pending_roster_requires_independent_exact_owner_and_count(self):
        for files, contract in ((FILES, PENDING), (LOCKED_FILES, {"lock": "other.lock", "groups": 1}),
                                (LOCKED_FILES, {"lock": "yarn.lock", "groups": 2})):
            self.tip = None
            self.calls.clear()
            with self.assertRaises(ValueError):
                branches.trial(CLI, files, node_pending=contract)
            self.assertFalse(self.workdir.exists())

    def test_unsafe_paths_are_held_before_any_cli_call(self):
        for key in ("../other", ".git/config", "nested/.git/hooks/sample"):
            with self.assertRaises(ValueError):
                branches.trial(CLI, {key: "synthetic"})
        self.assertFalse(self.calls)

    def test_report_continues_after_failures_without_paths_or_diagnostics(self):
        cases = {name: {"files": {}, "expected": {"patched": 1}}
                 for name in ("failed", "drift", "timeout", "ok")}
        output = io.StringIO()
        with patch("sys.argv", ["public_branches.py", "private-root", "--binary", __file__]), \
                patch.object(Path, "read_bytes", return_value=json.dumps(cases).encode()), \
                patch.object(branches, "read_files", return_value={}), \
                patch.object(branches, "trial", side_effect=[OSError("private-detail"), 2, subprocess.TimeoutExpired("private", 25), 1]), \
                contextlib.redirect_stdout(output):
            self.assertEqual(branches.main(), 1)
        self.assertEqual(output.getvalue().splitlines(),
                         ["failed rehearsal failed", "drift rehearsal failed", "timeout rehearsal timeout", "ok 1"])


class ContestedMove(unittest.TestCase):
    def test_exactly_one_winner_and_three_recognized_conflicts(self):
        reply = subprocess.CompletedProcess
        ok = reply([], 0, b'{"commit":"tip","restored":false}', b"")
        lost = reply([], 1, b"", b"renovo: git operation rejected\n")
        def move():
            return branches.contested_move(CLI, ".", {}, "withdraw-local", "base", "tree", "tip")

        for last in [lost, ok, reply([], -9, b"", lost.stderr),
                     reply([], 1, b"partial", lost.stderr), reply([], 1, b"", b"other")]:
            with patch.object(branches.subprocess, "run", side_effect=[ok, lost, lost, last]) as run:
                if last is lost:
                    self.assertEqual(move(), {"commit": "tip", "restored": False})
                else:
                    with self.assertRaises(ValueError):
                        move()
                self.assertEqual(run.call_count, 4)
        with patch.object(branches.subprocess, "run", return_value=lost), self.assertRaises(ValueError):
            move()


class GuardedGoRefusal(unittest.TestCase):
    def test_held_go_requires_exact_refusal_and_no_git_or_file_mutation(self):
        import hashlib
        files = {"go.mod": "module demo\n\ntoolchain go1.25.0\n", "go.sum": "fixture\n"}
        module = dict(file="go.mod", manager="gomod", datasource="go", name="demo", current="v1.2.3")
        tool = dict(file="go.mod", manager="gomod", datasource="golang-version", name="go", current="1.25.0")

        def group(name, dep, target):
            return {"name": name, "checked_files": ["go.mod"], "jobs": [{
                "manager": "gomod", "workspace": ".", "updates": [{"dep": dep, "next": target}],
            }]}

        plan = {"warnings": [], "groups": [group("held", module, "v1.2.4"), group("safe", tool, "1.25.1")]}
        digest = hashlib.sha256(json.dumps(plan).encode()).hexdigest()

        class ReachedPositive(Exception):
            pass

        for fault in [None, "plan-drift", "patch-success", "patch-output", "branch-reason",
                      "branch-ref-write", "branch-file-write", "branch-new-file"]:
            with self.subTest(fault=fault):
                calls = []

                def dispatch(argv, **options):
                    if argv[0] == "git":
                        return RUN(argv, **options)
                    self.assertEqual(argv[0], CLI)
                    args = argv[1:]
                    calls.append(tuple(args))
                    if args[0] == "extract":
                        return subprocess.CompletedProcess(argv, 0, json.dumps([module, tool]).encode())
                    if args[0] == "plan":
                        return subprocess.CompletedProcess(argv, 0,
                            json.dumps({**plan, "extra": 1} if fault == "plan-drift" else plan).encode())
                    if args[:2] == ("patch", "safe"):
                        raise ReachedPositive()
                    self.assertEqual(args[1], "held")
                    if args[0] == "patch" and fault == "patch-success":
                        return subprocess.CompletedProcess(argv, 0, b"{}")
                    if args[0] == "patch" and fault == "patch-output":
                        return subprocess.CompletedProcess(argv, 1, b"{}", branches.GO_ARTIFACT_HOLD)
                    if args[0] == "branch":
                        root = options["cwd"]
                        if fault == "branch-reason":
                            return subprocess.CompletedProcess(argv, 1, b"", b"unexpected\n")
                        if fault == "branch-ref-write":
                            RUN(["git", "update-ref", "refs/heads/unexpected", args[2]], cwd=root,
                                env=options["env"], check=True, capture_output=True)
                        if fault == "branch-file-write":
                            (root / "go.sum").write_text("changed")
                        if fault == "branch-new-file":
                            (root / "unexpected").write_text("changed")
                    return subprocess.CompletedProcess(argv, 1, b"", branches.GO_ARTIFACT_HOLD)

                expected = ReachedPositive if fault is None else ValueError
                with patch.object(branches.subprocess, "run", side_effect=dispatch), self.assertRaises(expected):
                    branches.trial(CLI, files, go_plan_sha256=digest, expected_holds=1)
                if fault is None:
                    self.assertEqual([call[0:2] for call in calls[-3:]],
                                     [("patch", "held"), ("branch", "held"), ("patch", "safe")])

    def test_reviewed_companion_holds_every_ordinary_branch_and_keeps_refs(self):
        import hashlib
        for manifest, lock, manager, datasource in [
                ("Cargo.toml", "Cargo.lock", "cargo", "crate"),
                ("Gemfile", "Gemfile.lock", "bundler", "rubygems")]:
            files = {manifest: "fixture", lock: "lock fixture"}
            dep = dict(file=manifest, manager=manager, datasource=datasource, name="demo", current="1.2.3")
            plan = {"warnings": [], "groups": [{
                "name": "held", "checked_files": [manifest], "jobs": [{
                    "manager": manager, "workspace": ".", "updates": [{"dep": dep, "next": "1.2.4"}],
                }],
            }]}
            digest = hashlib.sha256(json.dumps(plan).encode()).hexdigest()
            for fault in [None, "patch-success", "branch-ref-write", "branch-file-write", "wrong-count"]:
                with self.subTest(manager=manager, fault=fault):
                    calls = []

                    def dispatch(argv, **options):
                        if argv[0] == "git":
                            return RUN(argv, **options)
                        self.assertEqual(argv[0], CLI)
                        args = argv[1:]
                        calls.append(args[0])
                        if args[0] in ("extract", "plan"):
                            payload = [dep] if args[0] == "extract" else plan
                            return subprocess.CompletedProcess(argv, 0, json.dumps(payload).encode())
                        self.assertEqual(args[1], "held")
                        if args[0] == "patch" and fault == "patch-success":
                            return subprocess.CompletedProcess(argv, 0, b"{}")
                        if args[0] == "branch":
                            root = options["cwd"]
                            if fault == "branch-ref-write":
                                RUN(["git", "update-ref", "refs/heads/unexpected", args[2]], cwd=root,
                                    env=options["env"], check=True, capture_output=True)
                            if fault == "branch-file-write":
                                (root / lock).write_text("changed")
                        return subprocess.CompletedProcess(argv, 1, b"", branches.REVIEWED_ARTIFACT_HOLD)

                    with patch.object(branches.subprocess, "run", side_effect=dispatch):
                        if fault is None:
                            self.assertEqual(branches.trial(CLI, files, reviewed_plan_sha256=digest,
                                                           expected_holds=1), 0)
                            self.assertEqual(calls, ["extract", "plan", "patch", "branch"])
                        else:
                            with self.assertRaises(ValueError):
                                branches.trial(CLI, files, reviewed_plan_sha256=digest,
                                              expected_holds=2 if fault == "wrong-count" else 1)
