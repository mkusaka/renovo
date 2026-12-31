"""Check candidate lock-path coverage and keep upstream execution isolated."""
from copy import deepcopy
import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

import nuget_lock_candidate_oracle as candidate
import nuget_lock_oracle as locks


def rows():
    return [
        [path, locks.CANDIDATE_PATHS[path], [["nuget", "Alpha", "1.0.0"]],
         [locks.CANDIDATE_PATHS[path]] if locks.CANDIDATE_PATHS[path] in locks.FILES else []]
        for path in locks.PROJECTS
    ]


class CandidateLockPaths(unittest.TestCase):
    def test_every_selected_path_and_discovery_must_match(self):
        expected = rows()
        self.assertEqual(candidate.verify_rows(expected),
                         {"projects": 12, "discovered_locks": 9, "changed_discovery": 6})
        for i, path in enumerate(locks.PROJECTS):
            changed = deepcopy(expected)
            changed[i][1] += ".wrong"
            with self.assertRaises(ValueError):
                candidate.verify_rows(changed)
            changed = deepcopy(expected)
            changed[i][3] = [] if expected[i][3] else [expected[i][1]]
            with self.assertRaises(ValueError):
                candidate.verify_rows(changed)
        with self.assertRaises(ValueError):
            candidate.verify_rows(expected[:-1])

    def test_capture_binds_projects_to_verified_synthetic_tree(self):
        def observe(argv, *, cwd, input, env, **kwargs):
            home = Path(env["HOME"])
            self.assertEqual(cwd, "candidate")
            self.assertIn("--permission", argv)
            self.assertIn(f"--allow-fs-read={home}", argv)
            self.assertFalse(any("allow-fs-write" in item for item in argv))
            self.assertEqual(set(env), {"PATH", "HOME", "RENOVATE_X_IGNORE_RE2", "LOG_LEVEL"})
            staged = {path.relative_to(home).as_posix(): path.read_text()
                      for path in home.rglob("*") if path.is_file()}
            self.assertEqual(staged, locks.FILES)
            self.assertEqual(json.loads(input), {path: locks.FILES[path] for path in locks.PROJECTS})
            return subprocess.CompletedProcess(argv, 0, json.dumps({"rows": rows()}).encode())

        with patch.object(candidate, "verify_candidate") as verify, \
                patch.object(candidate.subprocess, "run", side_effect=observe):
            self.assertEqual(candidate.capture("candidate")["projects"], 12)
        verify.assert_called_once_with("candidate")


if __name__ == "__main__":
    unittest.main()
