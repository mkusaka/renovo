"""Exercise the Cargo graph replay against disposable Git objects and an offline CLI double."""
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
