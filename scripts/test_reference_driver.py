"""Verify failure propagation without executing or downloading upstream code."""
from pathlib import Path
import subprocess
import unittest


class ReferenceDriver(unittest.TestCase):
    def exercise(self, failures):
        path = Path(__file__).with_name("verify_reference.sh")
        script = path.read_text()
        tail = script[script.index("failed=()"):]
        # The fake interpreter identifies stages by script name alone. Treat
        # the command arguments as private even in a failed comparison.
        harness = r"""
set -euo pipefail
work=private-work
binary=private-binary
python3() {
  printf '%s\n' "${2##*/}"
  if [[ " $failures " == *" ${2##*/} "* ]]; then
    printf 'failure in %s\n' "$*" >&2
    return 7
  fi
}
"""
        return subprocess.run(["bash", "-c", harness + tail, "driver", "x", "y", "private-helper"],
                              env={"failures": failures}, text=True, capture_output=True, timeout=10)

    def test_collects_independent_mismatches_and_refuses_success(self):
        for failures in ["", "docker_calendar_oracle.py", "group_case_oracle.py public_replay.py",
                         "cargo_inheritance_oracle.py python_types_oracle.py group_benchmark.py"]:
            result = self.exercise(failures)
            self.assertEqual(result.returncode, int(bool(failures)))
            self.assertEqual(result.stdout.splitlines()[-1], "public_replay.py")
            self.assertNotIn("private-", result.stderr)
            for label in failures.split():
                self.assertIn(label + " (exit 7)", result.stderr)

    def test_failed_capture_prevents_dependent_replay(self):
        for stage in ["stage_public.py", "public_shadow_export.py"]:
            result = self.exercise(stage)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout.splitlines()[-1], stage)
