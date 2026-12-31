"""Check pinned NuGet extraction inputs and distinguish explicit lock holds from failures."""
from copy import deepcopy
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

import nuget_lock_oracle as locks
import xml_types_oracle as xml


def rows():
    return [[path, [["nuget", "Alpha", "1.0.0"]], [locks.PINNED[path]] if path in locks.PINNED else []]
            for path in locks.PROJECTS]


class NuGetLocks(unittest.TestCase):
    def test_staged_cases_and_node_probe_use_the_same_projects(self):
        def observe(argv, *, cwd, input, env, **kwargs):
            home = Path(env["HOME"])
            self.assertIn("--permission", argv)
            self.assertIn(f"--allow-fs-read={home}", argv)
            self.assertFalse(any("allow-fs-write" in item for item in argv))
            staged = {path.relative_to(home).as_posix(): path.read_text()
                      for path in home.rglob("*") if path.is_file()}
            self.assertEqual(staged, locks.FILES)
            self.assertEqual(json.loads(input)["projects"], {path: staged[path] for path in locks.PROJECTS})
            return subprocess.CompletedProcess(argv, 0, json.dumps(dict(rows=[], lockRows=rows())).encode())

        with patch.object(xml, "verify") as verify, patch.object(xml.subprocess, "run", side_effect=observe):
            self.assertEqual(xml.reference("pinned"), [])
        verify.assert_called_once_with("pinned")

    def test_candidate_lock_moves_force_review(self):
        expected = rows()
        self.assertEqual(len(expected), 12)
        locks.verify_rows(expected)
        for path, candidate in {
            "sibling/App.csproj": [],
            "named/App Web.Core.csproj": ["named/packages.App_Web.Core.lock.json"],
            "shared/a/A.csproj": ["shared/locks/A.packages.lock.json"],
            "shared/b/B.csproj": ["shared/locks/B.packages.lock.json"],
            "shared/nested/C.csproj": ["shared/locks/C.packages.lock.json"],
            "override/src/D.csproj": ["override/src/own.json"],
            "reset/src/E.csproj": ["reset/locks/E.packages.lock.json"],
            "nearest/src/F.csproj": ["nearest/locks/F.packages.lock.json"],
            "nearest/empty/G.csproj": ["nearest/locks/G.packages.lock.json"],
            "before/src/H.csproj": ["before/src/local.json"],
            "after/src/I.csproj": ["after/locks/I.packages.lock.json"],
        }.items():
            self.assertTrue(all(lock in locks.FILES for lock in candidate))
            changed = deepcopy(expected)
            changed[locks.PROJECTS.index(path)][2] = candidate
            with self.assertRaises(ValueError):
                locks.verify_rows(changed)
        with self.assertRaises(ValueError):
            locks.verify_rows(expected[1:])

    def test_candidate_path_expectations_do_not_redefine_the_reference(self):
        self.assertEqual(set(locks.PROJECTS), set(locks.CANDIDATE_PATHS))
        for path in locks.PROJECTS:
            resolved = locks.CANDIDATE_PATHS[path]
            if path == "nearest/empty/G.csproj":
                self.assertNotIn(resolved, locks.FILES)
                self.assertIn("nearest/locks/G.packages.lock.json", locks.FILES)
            elif path.startswith(("plain/", "named/")):
                self.assertNotIn(resolved, locks.FILES)
            else:
                self.assertIn(resolved, locks.FILES)
        self.assertEqual(locks.PINNED["nearest/src/F.csproj"], locks.CANDIDATE_PATHS["nearest/src/F.csproj"])
        for path in ("before/src/H.csproj", "after/src/I.csproj"):
            self.assertNotEqual(locks.PINNED[path], locks.CANDIDATE_PATHS[path])

    def test_only_an_explicit_refusal_counts_as_a_hold(self):
        def reply(argv, *, input, **kwargs):
            path, = [path for path in json.loads(input)["files"] if path.endswith(".csproj")]
            dep = dict(manager="nuget", datasource="nuget", name="Alpha", current="1.0.0", file=path)
            if argv[1] == "extract":
                return subprocess.CompletedProcess(argv, 0, json.dumps([dep]).encode(), b"")
            return subprocess.CompletedProcess(argv, 1, b"", b"renovo: unknown group\n")

        with patch.object(locks, "PROJECTS", ("sibling/App.csproj",)), \
                patch.object(locks.subprocess, "run", side_effect=reply), self.assertRaises(ValueError):
            locks.replay("unused")

    def test_disposable_git_replay_keeps_hidden_evidence_at_the_pinned_base(self):
        real_run = subprocess.run
        calls = []

        def observed(argv, **options):
            if argv[0] == "git":
                return real_run(argv, **options)
            root = options["cwd"]
            self.assertNotIn("GITHUB_TOKEN", options["env"])
            calls.append(argv[1])
            self.assertFalse((root / "shared/Directory.Build.props").exists())
            self.assertFalse((root / "sibling/packages.lock.json").exists())
            self.assertFalse((root / "named/packages.App_Web.Core.lock.json").exists())
            if argv[1] == "branch":
                payload = json.loads(options["input"])
                path, = payload["files"]
                if path != "plain/App.csproj":
                    message = ("unsupported project layout" if path.startswith(("sibling/", "named/")) else
                               "NuGet lock verification required")
                    return subprocess.CompletedProcess(argv, 1, b"", f"renovo: {message}\n".encode())
                data = dict(created=True, commit=payload["revision"])
            else:
                _, _, base, tree, tip = argv
                if tip != base:
                    diff = real_run(["git", "diff", "--name-only", base, tip], env=options["env"],
                                    cwd=root, capture_output=True, check=True, timeout=10)
                    self.assertEqual(len(diff.stdout.splitlines()), 1)
                    self.assertTrue(diff.stdout.endswith(b".csproj\n"))
                    return subprocess.CompletedProcess(argv, 1, b"", b"renovo: remote state differs from approval\n")
                data = dict(files=1, revision=base, tree=tree, commit=tip)
            return subprocess.CompletedProcess(argv, 0, json.dumps(data).encode(), b"")

        with patch.object(locks.subprocess, "run", side_effect=observed):
            for fmt in ("sha1", "sha256"):
                self.assertEqual(locks.checked_git("unused", fmt), 5)
        self.assertEqual(calls, ["branch", "stage-check"] * 10)
