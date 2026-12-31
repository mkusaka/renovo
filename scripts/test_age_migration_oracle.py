"""Controls for distinguishing an expected timestamp-mode gap from a failure."""
import subprocess
import unittest
from unittest.mock import patch

import age_migration_oracle as oracle


def reference_rows():
    return [
        [
            {"elapsed": elapsed, "age": age, "decisions": decisions}
            for elapsed, decisions in (
                (None, [bool(age), False]),
                (-1, [bool(age), bool(age)]),
                (age - 1 if age else 1, [bool(age), bool(age)]),
                (age, [False, False]),
            )
        ]
        for age in (0, 88200, 86400)
    ]


class TimestampDecisionTests(unittest.TestCase):
    def compare(self, rows, rejection=None):
        def migrate(_binary, command, policy):
            self.assertEqual(command, ["migrate", "--renovate-age-buffer"])
            return policy

        def eligible(_binary, config, kind, elapsed, *, missing_pending=False):
            self.assertEqual(kind, "patch")
            behaviour = config["minimumReleaseAgeBehaviour"]
            if behaviour == "timestamp-optional":
                if elapsed is None:
                    return True
                self.assertFalse(missing_pending)
            else:
                self.assertEqual(behaviour, "timestamp-required")
            threshold = 0
            if config.get("minimumReleaseAge"):
                threshold = 86400 if "minimumReleaseAgeBuffer" in config else 88200
            expected_pending = elapsed is None and threshold > 0
            self.assertEqual(missing_pending, expected_pending)
            return not threshold or (elapsed is not None and elapsed >= threshold)

        with patch.object(oracle, "call", side_effect=migrate), patch.object(
            oracle, "eligible", side_effect=eligible
        ), patch.object(oracle.subprocess, "run", return_value=rejection or subprocess.CompletedProcess(
            [], 1, b"", b"renovo: migration failed\n"
        )):
            return oracle.timestamp_decisions("renovo", rows)

    def test_counts_only_optional_missing_timestamp_gaps(self):
        self.assertEqual(self.compare(reference_rows()), {
            "required_matches": 12,
            "optional_matches": 12,
            "optional_policy_differences": 2,
        })

    def test_rejects_new_or_disappearing_optional_gaps(self):
        for case in (0, 1):
            with self.subTest(case=case):
                rows = reference_rows()
                rows[1][case]["decisions"][1] = (case == 0)
                with self.assertRaises(ValueError):
                    self.compare(rows)

    def test_rejects_crashes_and_unexpected_diagnostics(self):
        diagnostic = b"renovo: migration failed\n"
        for code, stdout, stderr in (
            (-11, b"", diagnostic),
            (101, b"", b"panic"),
            (1, b"", b"renovo: invalid snapshot\n"),
            (1, b"{}", diagnostic),
        ):
            with self.subTest(code=code, stdout=stdout, stderr=stderr):
                error = subprocess.CompletedProcess(["renovo", "migrate"], code, stdout, stderr)
                with self.assertRaises(ValueError):
                    self.compare(reference_rows(), error)


class WildcardDecisionTests(unittest.TestCase):
    def test_bad_upstream_wildcard_is_rejected_before_native_review(self):
        broken = {
            "migratedConfig": {"packageRules": [{"groupName": "all", "matchPackageNames": ["/*/"]}]},
            "groups": ["all", "all", "all"],
        }
        with patch.object(oracle, "call") as call:
            with self.assertRaises(ValueError):
                oracle.wildcard_decisions("renovo", [broken] * len(oracle.LEGACY_WILDCARDS))
        call.assert_not_called()

    def test_a_disappearing_wildcard_matrix_is_rejected(self):
        with self.assertRaises(ValueError):
            oracle.wildcard_decisions("renovo", [])
