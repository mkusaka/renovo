"""Exercise public upgrade, refusal and rollback without publishing a build."""
import hashlib
from pathlib import Path
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

import rehearse_public_switch as rehearsal
from rollout_shadow import PUBLIC_SHADOW_LIMITS, inspect


@unittest.skipUnless(sys.platform == "linux", "Linux selector")
class PublicSwitch(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        self.builds = [root / name for name in ("before", "after")]
        for binary in self.builds:
            binary.write_bytes(binary.name.encode())
        self.corpus = root / "corpus"
        self.corpus.mkdir()
        for index in range(16):
            for role in ("snapshot", "reference"):
                (self.corpus / f"{index:02}.{role}.json").write_text("{}")
        self.pin = inspect(self.corpus, *PUBLIC_SHADOW_LIMITS)["sha256"]
        self.enterContext(patch.object(rehearsal, "PUBLIC_SHADOW_PIN", self.pin))
        self.enterContext(patch.object(rehearsal.activate, "service_uid", return_value=1000))
        self.scratch = root / "scratch"
        self.scratch.mkdir()
        self.calls = []

    def validate(self, target, spec):
        content = target.read_bytes()
        self.assertEqual(target.name, hashlib.sha256(content).hexdigest())
        self.calls.append((content, spec[-1]))
        if spec != (self.corpus, *PUBLIC_SHADOW_LIMITS, self.pin):
            raise ValueError("unexpected approval")

    def run_trial(self):
        with patch("rollout_shadow.validate", side_effect=self.validate):
            return rehearsal.rehearse(*self.builds, self.corpus, self.scratch)

    def test_only_verified_transitions_reach_selection(self):
        readings = iter(((4, b"after", 100), (5, b"before", 350)))

        def clock():
            calls, selected, now = next(readings)
            self.assertEqual(len(self.calls), calls)
            [root] = self.scratch.iterdir()
            self.assertEqual(rehearsal.activate.current(root), hashlib.sha256(selected).hexdigest())
            return now

        with patch.object(rehearsal, "monotonic_ns", side_effect=clock) as timer:
            report = self.run_trial()
        self.assertEqual(timer.call_count, 2)
        self.assertEqual(report, dict(schema=1, cases=16, successful_switches=3,
                                      idempotent_replays=1, rejected_attempts=2, rollback=True,
                                      rollback_ns=250, rollback_verified_builds=2))
        self.assertEqual(self.calls, [(b"before", self.pin), (b"after", "0" * 64),
                                      (b"after", self.pin), (b"after", self.pin), (b"before", self.pin)])
        self.assertFalse(list(self.scratch.iterdir()))

    def test_nonpositive_rollback_duration_cannot_produce_evidence(self):
        with patch.object(rehearsal, "monotonic_ns", side_effect=(100, 100)):
            with self.assertRaises(ValueError):
                self.run_trial()
        self.assertEqual(len(self.calls), 5)
        self.assertFalse(list(self.scratch.iterdir()))

    def test_same_build_and_changed_pair_fail_before_execution(self):
        with self.assertRaises(ValueError):
            rehearsal.rehearse(self.builds[0], self.builds[0], self.corpus, self.scratch)
        (self.corpus / "15.reference.json").write_text("[]")
        with self.assertRaises(ValueError):
            self.run_trial()
        self.assertFalse(self.calls)
        self.assertFalse(list(self.scratch.iterdir()))

    def test_unexpected_acceptance_cannot_pass_as_a_hold(self):
        with patch("rollout_shadow.validate", return_value={}):
            with self.assertRaisesRegex(ValueError, "unexpected switch acknowledgement"):
                rehearsal.rehearse(*self.builds, self.corpus, self.scratch)
        self.assertFalse(list(self.scratch.iterdir()))
