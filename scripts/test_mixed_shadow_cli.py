"""Exercise the serial-to-four-way handoff with an offline echo planner."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from rollout_shadow import inspect
from upstream import REVISION


@unittest.skipUnless(sys.platform == "linux", "Linux child RSS accounting")
class MixedShadowCommand(unittest.TestCase):
    def test_ordered_inputs_and_redacted_failure(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            binary = root / "planner"
            binary.write_text('#!/bin/sh\n[ "$1" = plan ] || exit 1\nexec /bin/cat\n')
            binary.chmod(0o700)
            for index in range(4):
                report = dict(schema=1, groups=[], warnings=[])
                data = json.dumps(report).encode() + b" " * index
                reference = dict(report, revision=REVISION, snapshot_sha256=hashlib.sha256(data).hexdigest())
                (root / f"{index}.snapshot.json").write_bytes(data)
                (root / f"{index}.reference.json").write_text(json.dumps(reference))
            pin = inspect(root, 262144, 5000)["sha256"]

            def invoke(*source):
                return subprocess.run([sys.executable, "-B", str(Path(__file__).with_name("mixed_shadow.py")),
                                       str(root), "--binary", str(binary), "--max-rss-kib", "262144",
                                       "--max-median-ms", "5000", "--max-total-kib", "1048576", *source],
                                      capture_output=True, timeout=30)

            result = invoke("--approved", pin)
            self.assertEqual(result.returncode, 0, result.stderr)
            summary = json.loads(result.stdout)
            self.assertEqual((summary["cases"], summary["batches"]), (4, 1))
            self.assertGreater(summary["peak_sum_kib"], summary["peak_rss_kib"])
            self.assertEqual(set(summary), {"cases", "batches", "peak_sum_kib", "peak_rss_kib", "slowest_ms"})
            result = invoke("--public-npm")
            self.assertEqual(result.returncode, 1)
            self.assertEqual(result.stdout, b"")
            self.assertEqual(result.stderr, b"Mixed shadow replay failed\n")
