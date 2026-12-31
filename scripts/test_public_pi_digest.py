import hashlib
import json
from pathlib import Path
from subprocess import CompletedProcess
import unittest
from unittest.mock import patch

import public_pi_digest as replay


class PublicPiDigest(unittest.TestCase):
    def test_request_binds_source_and_keeps_candidate_evidence_synthetic(self):
        source = "workflow bytes\n"
        action = "actions/checkout"
        req = replay.review_request(source, "policy", action, None)
        self.assertEqual(req["source_sha256"], hashlib.sha256(source.encode()).hexdigest())
        self.assertEqual((req["tag"], req["current"]), replay.ACTIONS[action])
        self.assertEqual(req["metadata"], {"sha": req["next"]})
        self.assertNotEqual(req["current"], req["next"])
        self.assertIsNone(req["published"])
        self.assertEqual(req["occurrences"], 1)

    @patch("public_pi_digest.review")
    def test_original_policy_rejection_is_required_before_projected_review(self, review):
        review.return_value = CompletedProcess([], 1, b"", b"unrelated error\n")
        with self.assertRaises(ValueError):
            replay.compare(Path("/renovo"), "original", "workflow", {"actions/checkout": [{}] * 4})
        review.assert_called_once()

    @patch("public_pi_digest.review")
    def test_compare_uses_one_original_and_four_projected_reviews(self, review):
        facts = [{"status": status} for status in ("missing_timestamp", "too_recent", "checks_passed", "checks_passed")]
        review.side_effect = [CompletedProcess([], 1, b"", b"renovo: invalid digest review\n")] + [
            CompletedProcess([], 0, json.dumps(fact).encode(), b"") for fact in facts
        ]
        replay.compare(Path("/renovo"), "original", "workflow", {"actions/checkout": facts})
        self.assertEqual(review.call_args_list[0].args[1]["config"], "original")
        for attempt, age in zip(review.call_args_list[1:], replay.AGES, strict=True):
            request = attempt.args[1]
            self.assertEqual(json.loads(request["config"]), replay.POLICY)
            self.assertEqual(request["published"], None if age is None else replay.NOW - age)
