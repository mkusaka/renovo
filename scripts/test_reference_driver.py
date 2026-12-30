"""Verify failure propagation without executing or downloading upstream code."""
from pathlib import Path
import subprocess
import unittest

from groups_oracle import ARCHIVE_SHA256, REVISION
import upstream


class ReferenceDriver(unittest.TestCase):
    def test_inventory_and_archive_use_the_same_upstream_revision(self):
        root = Path(__file__).resolve().parents[1]
        driver = (root / "scripts/verify_reference.sh").read_text()
        self.assertEqual(REVISION, upstream.REVISION)
        self.assertEqual([line.strip() for line in driver.splitlines() if line.strip().startswith("rev=")],
                         [f"rev={REVISION}"])
        self.assertIn(f"'{ARCHIVE_SHA256}  renovate.tgz' | sha256sum -c -", driver)
        self.assertIn(f"/renovatebot/renovate/commit/{REVISION})", (root / "docs/upstream.md").read_text())
        self.assertIn(f"(upstream.md) at `{REVISION}`.", (root / "docs/provider-inventory.md").read_text())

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

    def test_container_and_action_reference_checks_all_gate_success(self):
        providers = (
            "docker_calendar", "dockerfile", "docker_compose", "digest", "actions_docker",
            "actions_manifest", "actions_services", "actions_pnpm", "actions_runtime", "actions_lts",
        )
        stages = [f"{provider}_oracle.py" for provider in providers]
        result = self.exercise(" ".join(stages))
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stdout.splitlines()[-1], "public_replay.py")
        self.assertNotIn("private-", result.stderr)
        for stage in stages:
            with self.subTest(stage=stage):
                self.assertEqual(result.stdout.splitlines().count(stage), 1)
                self.assertEqual(result.stderr.count(f"{stage} (exit 7)"), 1)
