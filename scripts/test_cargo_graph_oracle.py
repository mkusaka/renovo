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
BEFORE = {"Cargo.toml": '[dependencies]\nlib = "1.0.0"\n', "Cargo.lock": 'version = "1.0.0"\n'}
AFTER = {path: body.replace("1.0.0", "1.0.1") for path, body in BEFORE.items()}


class CargoBranchReplay(unittest.TestCase):
    def exercise(self, mode):
        calls = []

        def dispatch(argv, **options):
            if argv[0] == "git":
                self.assertNotIn(argv[1], ("clone", "fetch", "pull", "push"))
                return RUN(argv, **options)
            self.assertEqual(argv[:3], ("offline-cli", "branch-cargo-update", "trial"))
            base = argv[3]
            self.assertEqual(json.loads(options["input"]), dict(revision=base, files=BEFORE))
            self.assertEqual(set(options["env"]), {"HOME", "PATH", "GIT_CONFIG_GLOBAL", "GIT_CONFIG_NOSYSTEM"})
            root = Path(options["cwd"])
            calls.append(root)

            def git(*args, data=""):
                result = RUN(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                              *args], input=data.encode(), cwd=root, env=options["env"],
                             capture_output=True, check=True, timeout=10)
                return result.stdout.decode().strip()

            if len(calls) == 1:
                files = dict(AFTER)
                if mode == "extra":
                    files["unreviewed"] = "unexpected"
                if mode == "stale":
                    files["Cargo.lock"] = BEFORE["Cargo.lock"]
                entries = []
                for name, text in sorted(files.items()):
                    blob = git("hash-object", "-w", "--stdin", data=text)
                    entries.append(f"100644 blob {blob}\t{name}\n")
                tree = git("mktree", data="".join(entries))
                self.branch = f"renovo/{base}/{tree}"
                self.commit = git("commit-tree", tree, "-p", base, "-m", "Fixture")
                git("update-ref", "refs/heads/" + self.branch, base if mode == "wrong-tip" else self.commit)
            response = dict(branch="renovo/other" if mode == "wrong-name" else self.branch,
                            commit=self.commit, created=len(calls) == 1 or mode == "duplicate")
            return subprocess.CompletedProcess(argv, 0, json.dumps(response).encode())

        with patch.object(oracle.subprocess, "run", side_effect=dispatch):
            oracle.disposable_branch("offline-cli", {"files": BEFORE}, AFTER)
        self.assertEqual(len(calls), 2)
        self.assertEqual(calls[0], calls[1])
        self.assertFalse(calls[0].exists())

    def test_one_real_ref_with_idempotent_retry(self):
        self.exercise("normal")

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
