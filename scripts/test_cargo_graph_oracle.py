"""Exercise the Cargo graph replay against disposable Git objects and an offline CLI double."""
import base64
import hashlib
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

import cargo_graph_oracle as oracle

RUN = subprocess.run


class VersioningOptIn(unittest.TestCase):
    def test_explicit_flag_runs_versioning_after_graph_replay(self):
        binary = Path(__file__).resolve()
        root = Path("reviewed")
        snapshots = Path("corpus")
        argv = ["cargo_graph_oracle.py", str(snapshots), "--binary", str(binary), "--root", str(root)]
        with patch("cargo_graph_oracle.replay", return_value={"graphs": 2}) as replay, \
                patch("cargo_versioning_oracle.run", return_value={"comparisons": 4}) as versioning, \
                patch("builtins.print") as report, patch("sys.argv", argv):
            oracle.main()
            replay.assert_called_once_with(binary, snapshots, root)
            versioning.assert_not_called()
            self.assertEqual(json.loads(report.call_args.args[0]), {"graphs": 2})

            argv.append("--check-versioning")
            oracle.main()
            versioning.assert_called_once_with(root, snapshots, binary)
            self.assertEqual(json.loads(report.call_args.args[0]),
                             {"graphs": 2, "versioning": {"comparisons": 4}})
BEFORE = {"Cargo.toml": '[dependencies]\nlib = "1.0.0"\n', "Cargo.lock": 'version = "1.0.0"\n'}
AFTER = {path: body.replace("1.0.0", "1.0.1") for path, body in BEFORE.items()}


class CargoBranchReplay(unittest.TestCase):
    def exercise(self, mode, *, workspace=False):
        calls = []
        group = "shared" if workspace else "trial"
        files = dict(BEFORE)
        if workspace:
            files.update({"apps/a/Cargo.toml": "alpha", "apps/b/Cargo.toml": "beta"})
        request = dict(files=files, group=dict(name=group))

        def dispatch(argv, **options):
            if argv[0] == "git":
                self.assertNotIn(argv[1], ("clone", "fetch", "pull", "push"))
                return RUN(argv, **options)
            self.assertEqual(argv[:3], ("offline-cli", "branch-cargo-update", group))
            base = argv[3]
            self.assertEqual(len(base), 64 if workspace else 40)
            self.assertEqual(json.loads(options["input"]), dict(request, revision=base))
            self.assertEqual(set(options["env"]), {"HOME", "PATH", "GIT_CONFIG_GLOBAL", "GIT_CONFIG_NOSYSTEM"})
            root = Path(options["cwd"])
            calls.append(root)

            def git(*args, data=""):
                result = RUN(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                              *args], input=data.encode(), cwd=root, env=options["env"],
                             capture_output=True, check=True, timeout=10)
                return result.stdout.decode().strip()

            if workspace and len(calls) == 1:
                self.assertEqual(git("show", "HEAD:apps/b/Cargo.toml"), "beta# drift")
                if mode == "side-effect":
                    git("branch", "unexpected")
                return subprocess.CompletedProcess(argv, 1, b"", b"renovo: Cargo graph publication failed\n")
            first = len(calls) == (2 if workspace else 1)
            if first:
                changes = dict(AFTER)
                if mode == "extra":
                    changes["unreviewed"] = "unexpected"
                if mode == "stale":
                    changes["Cargo.lock"] = BEFORE["Cargo.lock"]
                if mode == "member":
                    changes["apps/b/Cargo.toml"] = "modified"
                for name, text in sorted(changes.items()):
                    blob = git("hash-object", "-w", "--stdin", data=text)
                    git("update-index", "--add", "--cacheinfo", "100644", blob, name)
                tree = git("write-tree")
                git("read-tree", base)
                self.branch = f"renovo/{base}/{tree}"
                self.commit = git("commit-tree", tree, "-p", base, "-m", "Fixture")
                git("update-ref", "refs/heads/" + self.branch, base if mode == "wrong-tip" else self.commit)
            response = dict(branch="renovo/other" if mode == "wrong-name" else self.branch,
                            commit=self.commit, created=first or mode == "duplicate")
            return subprocess.CompletedProcess(argv, 0, json.dumps(response).encode())

        with patch.object(oracle.subprocess, "run", side_effect=dispatch):
            oracle.disposable_branch("offline-cli", request, AFTER, workspace=workspace,
                                     object_format="sha256" if workspace else "sha1")
        self.assertEqual(len(calls), 3 if workspace else 2)
        self.assertEqual(len(set(calls)), 1)
        self.assertFalse(calls[0].exists())

    def test_one_real_ref_with_idempotent_retry(self):
        self.exercise("normal")
        self.exercise("normal", workspace=True)

    def test_workspace_preserves_non_default_member_and_rejects_ref_side_effects(self):
        for mode in ("side-effect", "member"):
            with self.subTest(mode=mode), self.assertRaises(ValueError):
                self.exercise(mode, workspace=True)

    def test_unknown_destinations_rejected_before_creating_a_repository(self):
        with patch.object(oracle, "TemporaryDirectory") as directory, self.assertRaises(ValueError):
            oracle.disposable_branch("offline-cli", {"files": {**BEFORE, "../other": ""}}, AFTER)
        directory.assert_not_called()

    def test_ref_claims_and_exact_tree_are_checked_independently(self):
        for mode in ("wrong-tip", "wrong-name", "extra", "stale", "duplicate"):
            with self.subTest(mode=mode), self.assertRaises(ValueError):
                self.exercise(mode)


class CargoBatchReplay(unittest.TestCase):
    def exercise(self, mode):
        cases = []
        rejections = []
        rows = [dict(package=name, resolved_dependencies=["one", "two"], previous_checksum="f" * 64)
                for name in ("rustix", "signal-hook")]
        request = dict(revision="a" * 40, files=BEFORE, trusted=rows,
                       group=dict(name="trial", updates=["rustix", "signal-hook"]))
        original = json.dumps(request)

        def dispatch(argv, **options):
            self.assertEqual(argv, ["offline-cli", "verify-cargo-update", "trial", "a" * 40])
            self.assertEqual(options["env"], {})
            data = json.loads(options["input"])
            changed = [row["package"] for row in data["trusted"]
                       if row["resolved_dependencies"] != ["one", "two"]]
            if changed:
                self.assertEqual(len(changed), 1)
                rejections.extend(changed)
                if mode != "accept":
                    err = b"renovo: invalid or unsupported Cargo graph\n"
                    return subprocess.CompletedProcess(argv, 1, b"", err if mode != "leak" else err + b"detail")
            updates = data["group"]["updates"]
            receipts = [row["package"] for row in data["trusted"]]
            annotated = data["files"] != BEFORE
            cases.append((updates != request["group"]["updates"], receipts != request["group"]["updates"], annotated))
            result = {k: text.replace(BEFORE[k], AFTER[k]) for k, text in data["files"].items()}
            if mode == "comments" and annotated:
                result = AFTER
            if mode == "reorder" and updates != receipts:
                result = BEFORE
            return subprocess.CompletedProcess(argv, 0, json.dumps(result).encode(), b"")

        with patch.object(oracle.subprocess, "run", side_effect=dispatch):
            oracle.check_order("offline-cli", request, AFTER)
        self.assertEqual(original, json.dumps(request))
        self.assertEqual(rejections, ["rustix", "signal-hook"])
        self.assertCountEqual(cases, [(True, False, False), (False, True, False),
                                      (True, True, False), (False, False, True)])

    def test_only_edge_order_is_binding(self):
        self.exercise("normal")

    def test_reordering_leaks_and_unrelated_edits_fail(self):
        for mode in ("accept", "leak", "comments", "reorder"):
            with self.subTest(mode=mode), self.assertRaises(ValueError):
                self.exercise(mode)


class CargoBatchLimit(unittest.TestCase):
    def test_generated_cases_differ_only_in_approval_count_and_corresponding_files(self):
        for count in (256, 257):
            request, expected = oracle.synthetic_batch(count)
            self.assertLess(len(json.dumps(request)), 256 * 1024)
            self.assertEqual(len(request["trusted"]), count)
            updates = request["group"]["updates"]
            self.assertEqual([u["dep"]["name"] for u in updates],
                             [r["package"] for r in reversed(request["trusted"])])
            original, report = oracle.audit(request["files"])
            changed, after = oracle.audit(expected)
            self.assertEqual(report, after)
            self.assertEqual(report["direct"], count)
            self.assertFalse(original.intersection(changed))
            for row in request["trusted"]:
                archive = base64.b64decode(row["crate_base64"], validate=True)
                self.assertEqual(hashlib.sha256(archive).hexdigest(), row["checksum"])
                self.assertIn(row["checksum"], expected["Cargo.lock"])
                self.assertNotIn(row["previous_checksum"], expected["Cargo.lock"])

    def test_boundary_replay_checks_full_patch_and_redacted_denial(self):
        with patch.object(oracle, "check_proposal") as verify:
            oracle.check_batch_limit("offline-cli")
        accepted, denied = verify.call_args_list
        self.assertEqual(len(accepted.args[1]["trusted"]), 256)
        self.assertEqual(set(accepted.args[2]), {"Cargo.toml", "Cargo.lock"})
        self.assertEqual(len(denied.args[1]["trusted"]), 257)
        self.assertIsNone(denied.args[2])
