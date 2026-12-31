"""Ensure reference post-update intent cannot become worker authority."""
import unittest
from unittest.mock import patch

import public_post_update_oracle as oracle


class PostUpdateOracle(unittest.TestCase):
    def test_reference_set_preserves_membership_but_not_duplicate_occurrences(self):
        self.assertEqual(oracle.canonical([oracle.HIGHEST,oracle.FEWER,oracle.FEWER]),
                         [oracle.FEWER,oracle.HIGHEST])
        with self.assertRaises(ValueError):
            oracle.canonical(["not-pinned-option"])
        with self.assertRaises(ValueError):
            oracle.canonical(oracle.HIGHEST)

    def test_every_option_is_held_even_when_trusted_and_applicable(self):
        yarn=dict(runtime="yarn_classic")
        branch=[oracle.HIGHEST]
        members=[branch,branch]
        denied=oracle.expected(yarn,branch,members,[])
        self.assertEqual(denied["effects"],[dict(option=oracle.HIGHEST,status="held_by_trusted_policy")])
        allowed=oracle.expected(yarn,branch,members,[oracle.HIGHEST])
        self.assertEqual(allowed["effects"],[dict(option=oracle.HIGHEST,status="worker_unimplemented")])
        mismatch=oracle.expected(yarn,[oracle.PNPM],[[oracle.PNPM],[oracle.PNPM]],[oracle.PNPM])
        self.assertEqual(mismatch["effects"],[dict(option=oracle.PNPM,status="not_applicable_to_runtime")])
        mixed=oracle.expected(yarn,branch,[branch,[]],[oracle.HIGHEST])
        self.assertEqual(mixed["outcome"],"mixed_member_options")
        self.assertEqual(mixed["effects"],[])
        self.assertTrue(all(not value["executable"] for value in (denied,allowed,mismatch,mixed)))

    @patch.object(oracle,"capture_table")
    def test_reference_never_receives_lock_contents_or_runtime_observations(self,capture):
        case=dict(raw="{}",manifest="{}",proposals={},group="sample",lock="raw lock bytes",
                  runtime="yarn_classic",runtime_version="1.22.22",expected_options=[])
        capture.return_value=[{}]
        self.assertEqual(oracle.capture("root",[case]),[{}])
        capture.assert_called_once_with("root",[dict(raw="{}",manifest="{}",proposals={},group="sample")])


if __name__=="__main__":
    unittest.main()
