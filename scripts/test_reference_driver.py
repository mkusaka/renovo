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

    def test_setup_reports_the_stage_without_tool_logs_or_paths(self):
        script = Path(__file__).with_name("verify_reference.sh").read_text()
        prefix = script[:script.index("failed=()")]
        # No fallback to real tools even if a new phase is added.
        harness = r"""
PATH=/no-reference-tools
mktemp() { command -p mktemp "$@"; }
rm() { command -p rm "$@"; }
noise() {
  printf 'private-diagnostic %s\n' "$PWD" >&2
  printf 'private-output %s\n' "$PWD"
  [[ "$1" != "$failure" ]] || return 7
}
curl() { noise curl; }
tar() { noise tar; }
mkdir() { noise mkdir; }
pnpm() { noise pnpm; }
node() { noise node; }
cmp() { noise cmp; }
sha256sum() { read -r checksum; noise sha256sum; }
openssl() {
  noise "$1" >/dev/null || return "$?"
  if [[ "$1" == base64 ]]; then printf '%s' "$digest"; fi
}
python3() {
  case "$2" in
    scripts/compare.py|scripts/rehearse.py) printf 'metrics\n' ;;
    *) noise "${2##*/}" ;;
  esac
}
"""
        digest = script.split('test "$digest" = ', 1)[1].split("'")[1]
        for stage, label in [("", ""), ("curl", "Renovate download"),
                             ("sha256sum", "Renovate checksum"), ("tar", "Renovate extraction"),
                             ("pnpm", "pnpm install"), ("dgst", "emoji digest"),
                             ("node", "Renovate import generation"),
                             ("semver_oracle.py", "semver capture"),
                             ("cmp", "semver snapshot comparison")]:
            with self.subTest(stage=stage):
                result = subprocess.run(["/bin/bash", "-c", harness + prefix],
                                        env={"failure": stage, "digest": digest}, text=True,
                                        capture_output=True, timeout=15)
                self.assertEqual(result.returncode, 7 if stage else 0)
                self.assertTrue(all(line == "metrics" for line in result.stdout.splitlines()))
                expected = f"Reference preparation failed: {label} (exit 7)\n" if stage else ""
                self.assertTrue(result.stderr == expected)
                if not stage:
                    self.assertEqual(len(result.stdout.splitlines()), 10)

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
  if [[ ${2##*/} == mixed_shadow.py || ( ${2##*/} == shadow.py && " $* " == *" --max-total-kib "* ) ]]; then
    [[ " $* " == *" --observe-overlap-if-available "* ]] || return 8
  fi
  if [[ " $failures " == *" ${2##*/} "* ]]; then
    printf 'private-stdout\n'
    printf 'failure in %s\n' "$*" >&2
    return 7
  fi
}
"""
        return subprocess.run(["bash", "-c", harness + tail, "driver", "x", "y", "private-helper"],
                              env={"failures": failures}, text=True, capture_output=True, timeout=10)

    def test_only_matching_numeric_failure_locations_are_printed(self):
        script = Path(__file__).with_name("verify_reference.sh").read_text()
        driver = script[script.index("report_stage()"):script.index("compare_stage()")]
        driver += """
python3() { printf '%s' "$detail"; return 7; }
report_stage scripts/dockerfile_oracle.py
"""
        good = "dockerfile_oracle.py: phase 4 case 18"
        for detail in [good, good + "\nprivate-value", good + "00", "private-" + good,
                       good.replace("dockerfile", "terraform_types"), ""]:
            result = subprocess.run(["bash", "-eu", "-c", driver], env={"detail": detail},
                                    capture_output=True, text=True, timeout=10)
            self.assertEqual(result.returncode, 7)
            self.assertEqual(result.stdout, "dockerfile_oracle.py\n")
            self.assertEqual(result.stderr, good + "\n" if detail == good else "")

    def test_group_failure_identifies_only_the_phase_and_case(self):
        script = Path(__file__).with_name("verify_reference.sh").read_text()
        driver = script[script.index("report_stage()"):script.index("compare_stage()")]
        driver += """
python3() { printf '%s' "$detail"; return 1; }
report_stage scripts/empty_groups_oracle.py
"""
        good = "empty_groups_oracle.py: phase 2 case 43"
        for detail in [good, good + "\nprivate-value", good.replace("empty_groups", "dockerfile")]:
            result = subprocess.run(["bash", "-eu", "-c", driver], env={"detail": detail},
                                    capture_output=True, text=True, timeout=10)
            self.assertEqual(result.returncode, 1)
            self.assertEqual(result.stdout, "empty_groups_oracle.py\n")
            self.assertEqual(result.stderr, good + "\n" if detail == good else "")

    def test_literal_ecosystem_location_is_static_and_allowlisted(self):
        script = Path(__file__).with_name("verify_reference.sh").read_text()
        driver = script[script.index("report_stage()"):script.index("compare_stage()")]
        driver += """
python3() { printf '%s' "$detail"; return 1; }
report_stage scripts/ecosystem_literal_more_oracle.py
"""
        good = "ecosystem_literal_more_oracle.py: phase 2 case 104"
        for detail in [good, good + "\nprivate-value", good.replace("literal_more", "literal")]:
            result = subprocess.run(["bash", "-eu", "-c", driver], env={"detail": detail},
                                    capture_output=True, text=True, timeout=10)
            self.assertEqual(result.returncode, 1)
            self.assertEqual(result.stdout, "ecosystem_literal_more_oracle.py\n")
            self.assertEqual(result.stderr, good + "\n" if detail == good else "")

    def test_collects_independent_mismatches_and_refuses_success(self):
        for failures in [
            "", "shadow.py", "mixed_shadow.py", "manager_schedule_oracle.py", "manager_age_oracle.py",
            "pr_limits_oracle.py",
            "exact_versioning_oracle.py npm_timestamp_matrix.py best_practices_oracle.py",
            "public_migration_inventory.py public_pi_digest.py public_pnpm_age.py public_pnpm_age_guards.py",
            "docker_calendar_oracle.py", "group_case_oracle.py public_replay.py",
            "cargo_inheritance_oracle.py python_types_oracle.py group_benchmark.py",
        ]:
            result = self.exercise(failures)
            self.assertEqual(result.returncode, int(bool(failures)))
            self.assertEqual(result.stdout.splitlines()[-1], "public_replay.py")
            self.assertEqual(result.stdout.splitlines().count("mixed_shadow.py"), 1)
            self.assertEqual(result.stdout.splitlines().count("manager_age_oracle.py"), 1)
            self.assertEqual(result.stdout.splitlines().count("pr_limits_oracle.py"), 1)
            self.assertFalse("private-" in result.stdout + result.stderr)
            for label in failures.split():
                self.assertIn(label + " (exit 7)", result.stderr)

    def test_failed_capture_prevents_dependent_replay(self):
        for stage in ["stage_public.py", "public_shadow_export.py"]:
            result = self.exercise(stage)
            self.assertNotEqual(result.returncode, 0)
            self.assertEqual(result.stdout.splitlines()[-1], stage)
            self.assertFalse("private-" in result.stdout + result.stderr)

    def test_container_and_action_reference_checks_all_gate_success(self):
        providers = (
            "docker_calendar", "dockerfile", "docker_compose", "digest", "actions_docker",
            "actions_manifest", "actions_services", "actions_pnpm", "actions_runtime", "actions_lts",
        )
        stages = [f"{provider}_oracle.py" for provider in providers]
        result = self.exercise(" ".join(stages))
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stdout.splitlines()[-1], "public_replay.py")
        self.assertFalse("private-" in result.stdout + result.stderr)
        for stage in stages:
            with self.subTest(stage=stage):
                self.assertEqual(result.stdout.splitlines().count(stage), 1)
                self.assertEqual(result.stderr.count(f"{stage} (exit 7)"), 1)

    def test_public_replay_failure_reports_only_strict_stage_projection(self):
        import json
        import sys
        from public_replay import stages
        path = Path(__file__).with_name("verify_reference.sh")
        script = path.read_text()
        driver = script[script.index("report_stage()"):script.index("compare_stage()")]
        driver += """
python3() {
  if [[ "$1" == -I ]]; then "$actual_python" "$@"; else
    printf '%s' "$detail"; return 1
  fi
}
report_stage "$public_replay"
"""
        names = [name for name, _, _ in stages(None, None, None, None, None)]
        failures = {"public_corpus": {"exit_code": 1}, "branches_sha256": {"timeout_seconds": 600}}
        report = {"schema": 1, "binary_sha256": "a" * 64, "helper_sha256": "b" * 64,
                  "stages": {name: "failed" if name in failures else "passed" for name in names},
                  "failures": failures, "passed": len(names) - len(failures)}
        good = json.dumps(report)
        expected = ("public_replay.py: stage 1 public_corpus exit 1\n"
                    "public_replay.py: stage 26 branches_sha256 timeout 600\n")
        for detail in [good, good + "\nprivate-output", json.dumps({**report, "private": "no"}), "private"]:
            result = subprocess.run(["bash", "-eu", "-c", driver],
                                    env={"detail": detail, "actual_python": sys.executable,
                                         "public_replay": str(path.with_name("public_replay.py").resolve())},
                                    capture_output=True, text=True, timeout=10)
            self.assertEqual(result.returncode, 1)
            self.assertEqual(result.stdout, "public_replay.py\n")
            self.assertEqual(result.stderr, expected if detail == good else "")
