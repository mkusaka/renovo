"""Exercise the offline driver without running any external executable."""
import contextlib
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tempfile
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
                patch.object(replay.subprocess, "run", side_effect=side_effect) as run:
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
            if "--helper" in argv:
                helper = argv[argv.index("--helper") + 1]
                self.assertNotEqual(helper, self.helper)
                self.assertEqual(helper.read_bytes(), b"helper")
            return subprocess.CompletedProcess(argv, 0)

        status, report, run = self.invoke(success)
        self.assertEqual(status, 0)
        self.assertEqual(report["binary_sha256"], hashlib.sha256(b"cli").hexdigest())
        self.assertEqual(report["passed"], 22)
        self.assertEqual(run.call_count, report["passed"])
        self.assertEqual(len(report["stages"]), report["passed"])
        self.assertTrue({"npm_both", "npm_installed", "branches_sha1", "branches_sha256",
                         "public_grouping", "performance"}.issubset(report["stages"]))
        self.assertEqual(len(seen), 1)
        self.assertFalse(seen.pop().exists())

    def test_stage_errors_do_not_hide_later_results(self):
        def failed(argv, **options):
            if "--locked-only" in argv:
                return subprocess.CompletedProcess(argv, 1, stderr=b"private diagnostic")
            if Path(argv[4]).name == "public_custom.py":
                raise OSError("private diagnostic")
            if Path(argv[4]).name == "public_shadow.py":
                return subprocess.CompletedProcess(argv, -9)
            return subprocess.CompletedProcess(argv, 0)

        status, report, _ = self.invoke(failed)
        self.assertEqual(status, 1)
        self.assertEqual(report["passed"], 19)
        self.assertEqual({name for name, state in report["stages"].items() if state == "failed"},
                         {"npm_installed", "public_custom", "shadow"})
        self.assertEqual(report["stages"]["performance"], "passed")

    def test_missing_input_prevents_any_stage(self):
        self.helper.unlink()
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
