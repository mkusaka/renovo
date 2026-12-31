"""Exercise composed dispatch evidence with local fixtures and synthetic remote observations."""
from contextlib import nullcontext
import json
import unittest
from unittest.mock import call, patch

import review_dispatch
import test_verify_candidates
from verify_candidates import MACHINES, pair_digest
from verify_preview import verify


class ReviewDispatch(unittest.TestCase):
    def setUp(self):
        candidate = test_verify_candidates.Pair()
        self.addCleanup(candidate.doCleanups)
        candidate.setUp()
        self.directory = candidate.root
        self.revision = candidate.revision
        self.run_id = 101
        hashes = {}
        self.binaries = {}
        self.receipts = []
        for arch in ("x86_64", "aarch64"):
            binary = candidate.create(arch, MACHINES[arch])
            path = self.directory / ("renovo-linux-" + arch)
            receipt = verify((path / "renovo.tar.gz").read_bytes(),
                             (path / "SHA256SUMS").read_bytes(), binary, (), arch)
            hashes[arch] = receipt["archive_sha256"]
            self.binaries[arch] = receipt["binary_sha256"]
            dest = self.directory / (arch + ".json")
            dest.write_text(json.dumps(receipt))
            self.receipts.append(dest)
        self.pair = dict(revision=self.revision, sha256=hashes, signing_run=dict(id=101, attempt=2))
        self.summary = json.dumps(self.pair).encode()
        self.approval = pair_digest(self.pair)
        self.hosted = dict(run_id=self.run_id, attempt=3, jobs={str(i): i for i in range(8)})
        self.checkout = self.enterContext(patch.object(review_dispatch, "reviewed_checkout"))
        self.jobs = self.enterContext(patch.object(review_dispatch, "audit_jobs", return_value=self.hosted))
        self.authenticate = self.enterContext(patch("verify_candidates.authenticate", return_value={(101, 2)}))

    def review(self, **overrides):
        fields = dict(directory=self.directory, revision=self.revision, run_id=self.run_id,
                      summary=self.summary, approval=self.approval, receipts=self.receipts)
        return review_dispatch.audit(**(fields | overrides))

    def test_archives_and_steps_bind_to_same_approved_attempt(self):
        self.authenticate.return_value = {(101, 2), (101, 3)}
        self.assertEqual(self.review(), dict(schema=1, revision=self.revision, run_id=self.run_id,
                                             run_attempt=3, signing_attempt=2,
                                             verified_architectures=2, verified_jobs=8))
        self.assertEqual(self.jobs.call_args_list, [call(self.revision, self.run_id, summary=self.summary)] * 2)
        self.assertEqual(self.checkout.call_args_list, [call(self.revision)] * 2)
        self.assertEqual(self.authenticate.call_count, 2)

    def test_rejects_unapproved_summary_or_wrong_dispatch_before_hosted_queries(self):
        for overrides in ({"approval": "f" * 64}, {"run_id": 102},
                          {"summary": b'{"signing_run":null,' + self.summary[1:]}):
            with self.subTest(overrides=overrides), self.assertRaises(ValueError):
                self.review(**overrides)
        self.checkout.assert_not_called()
        self.jobs.assert_not_called()
        self.authenticate.assert_not_called()

    def test_rejects_a_signing_attempt_missing_from_either_archive(self):
        self.authenticate.side_effect = [{(101, 2)}, {(101, 3)}]
        with self.assertRaises(ValueError):
            self.review()
        self.jobs.assert_called_once()

    def test_rejects_binary_receipt_or_common_inventory_mismatch(self):
        originals = [path.read_text() for path in self.receipts]
        self.receipts[1].write_text(json.dumps(dict(json.loads(originals[1]), binary_sha256="f" * 64)))
        with self.assertRaises(ValueError):
            self.review()
        self.assertEqual(self.authenticate.call_count, 2)
        self.authenticate.reset_mock()

        for path, source in zip(self.receipts, originals, strict=True):
            path.write_text(json.dumps(dict(json.loads(source), sbom_sha256="f" * 64)))
        with self.assertRaises(ValueError):
            self.review()
        self.authenticate.assert_not_called()

    def test_rejects_hosted_change_or_receipt_replacement_after_verification(self):
        self.jobs.side_effect = [self.hosted, dict(self.hosted, attempt=4)]
        with self.assertRaises(ValueError):
            self.review()
        self.assertEqual(self.jobs.call_count, 2)
        self.jobs.reset_mock()

        def change_receipt(*args, **kwargs):
            if self.jobs.call_count == 2:
                path = self.receipts[1]
                raw = json.loads(path.read_text())
                path.write_text(json.dumps(dict(raw, binary_sha256="f" * 64)))
            return self.hosted

        self.jobs.side_effect = change_receipt
        with self.assertRaises(ValueError):
            self.review()
        self.assertEqual(self.jobs.call_count, 2)

    def test_rejects_changed_checkout_inventory_after_hosted_recheck(self):
        expected = review_dispatch.inventory_digest()
        with patch.object(review_dispatch, "inventory_digest", side_effect=(expected, "f" * 64)):
            with self.assertRaises(ValueError):
                self.review()
        self.assertEqual(self.checkout.call_count, 2)
        self.assertEqual(self.jobs.call_count, 2)

    def test_passes_reviewed_run_and_approval_to_archive_check(self):
        with patch.object(review_dispatch, "check_pair",
                          return_value=nullcontext((self.pair, self.binaries, {}))) as check:
            self.review()
        check.assert_called_once_with(self.directory, self.revision, run=(101, 3), approval=self.approval)


if __name__ == "__main__":
    unittest.main()
