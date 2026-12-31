"""Compare synthetic approvals, installed bytes and live-check identities."""
import copy
import fcntl
import hashlib
import json
import os
from pathlib import Path
import platform
import tempfile
import unittest
from unittest.mock import patch

import verify_promotion as audit
from verify_candidates import pair_digest


@unittest.skipUnless(platform.system() == "Linux", "Linux installation")
class Promotion(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        install = root / "install"
        install.mkdir(mode=0o700)
        binary = hashlib.sha256(b"synthetic").hexdigest()
        self.target = install / binary
        self.target.write_bytes(b"synthetic")
        self.target.chmod(0o500)
        (install / "current").symlink_to(binary)
        arch = platform.machine()
        pair = dict(revision="a"*64, signing_run={"id": 11, "attempt": 2},
                    sha256=dict(x86_64="b"*64, aarch64="c"*64))
        receipts = []
        for label, archive in pair["sha256"].items():
            entry = root / label
            entry.write_text(json.dumps(dict(schema=1, arch=label, archive_sha256=archive,
                                             binary_sha256=binary if arch == label else "d"*64,
                                             sbom_sha256="e"*64)))
            receipts.append(entry)
        corpus = Path(__file__).resolve().parents[1] / "fixtures/oracle"
        shadow = audit.inspect(corpus, 65536, 2000)
        evidence = dict(schema=1, arch=arch, policy_sha256="f"*64, max_rss_kib=65536, max_median_ms=2000,
                        archive_sha256=pair["sha256"][arch], shadow_sha256=shadow["sha256"])
        self.kwargs = dict(directory=install, revision=pair["revision"], previous="empty",
                           pair=pair_digest(pair), receipts=receipts, policy="f"*64, corpus=corpus,
                           shadow=shadow["sha256"])
        checks = {"revision": pair["revision"], "jobs": {"ci.yml": {"test": 1}}}
        self.doc = dict(current=binary, previous="empty", signed_pair=pair, evidence=evidence,
                        shadow=dict(shadow, peak_rss_kib=5000, slowest_median_ms=12.5),
                        checks=copy.deepcopy(checks))
        mock = patch("verify_promotion.check", return_value=checks)
        self.review = mock.start()
        self.addCleanup(mock.stop)

    def read(self, doc):
        return audit.audit(json.dumps(doc).encode(), **self.kwargs)

    def test_local_install_matches_independent_receipts(self):
        self.assertEqual(self.read(self.doc)["binary_sha256"], self.target.name)
        self.review.assert_called_once_with(self.kwargs["revision"])
        self.kwargs["receipts"].reverse()
        with self.assertRaises(ValueError):
            self.read(self.doc)

    def test_activation_output_round_trips_without_executing_the_fixture(self):
        from activate import activate
        from test_verify_candidates import Pair
        from verify_preview import MACHINES, verify

        pair = Pair("test_pair_checks_each_claim_and_machine")
        pair.setUp()
        self.addCleanup(pair.doCleanups)
        archives = {}
        for arch, path in zip(("x86_64", "aarch64"), self.kwargs["receipts"], strict=True):
            binary = pair.create(arch, MACHINES[arch])
            root = pair.root / ("renovo-linux-" + arch)
            receipt = verify((root / "renovo.tar.gz").read_bytes(),
                             (root / "SHA256SUMS").read_bytes(), binary, (), arch)
            path.write_text(json.dumps(receipt))
            archives[arch] = receipt["archive_sha256"]
        summary = dict(revision=pair.revision, sha256=archives, signing_run=dict(id=101, attempt=2))
        policy = b"synthetic policy"
        self.kwargs.update(revision=pair.revision, pair=pair_digest(summary),
                           policy=hashlib.sha256(policy).hexdigest(), previous=self.target.name)
        self.review.return_value["revision"] = pair.revision
        shadow = (self.kwargs["corpus"], 65536, 2000, self.kwargs["shadow"])
        with patch("activate.reviewed_checkout"), patch("activate.service_uid", return_value=1001), \
             patch("activate.validate_deployment"), patch("rollout_shadow.validate", return_value=self.doc["shadow"]), \
             patch("verify_candidates.authenticate", return_value={(101, 2)}), \
             patch("release_checks.check", return_value=self.review.return_value):
            record = activate(pair.root, pair.revision, self.target.parent, self.target.name,
                              archives[platform.machine()], approved_pair=self.kwargs["pair"],
                              policy=(policy, 1, 1001), shadow=shadow, promote_main=True)
        self.assertNotEqual(record["current"], self.target.name)
        self.assertEqual(self.read(record)["binary_sha256"], record["current"])
        self.review.return_value = {"revision": pair.revision, "jobs": {}}
        with self.assertRaises(ValueError):
            self.read(record)

    def test_mismatches(self):
        for keys, value in (
            ("previous", "a"*64), ("current", "9"*64), ("signed_pair.signing_run.id", 2),
            ("evidence.schema", True), ("evidence.policy_sha256", "a"*64),
            ("evidence.archive_sha256", "d"*64), ("evidence.max_rss_kib", 65537),
            ("shadow.cases", 1), ("shadow.peak_rss_kib", 65537),
            ("shadow.slowest_median_ms", 2001), ("shadow.slowest_median_ms", False),
            ("shadow.slowest_median_ms", float("nan")), ("shadow.extra", "unreviewed"),
            ("checks.jobs.ci.yml", {"test": True}), ("extra", "unexpected"),
        ):
            with self.subTest(key=keys):
                doc = copy.deepcopy(self.doc)
                if keys.startswith("checks."):
                    doc["checks"]["jobs"]["ci.yml"] = value
                else:
                    target = doc
                    *parents, key = keys.split(".")
                    for parent in parents:
                        target = target[parent]
                    target[key] = value
                with self.assertRaises(ValueError):
                    self.read(doc)

    def test_reopen_shadow_after_remote_review(self):
        import shutil
        corpus = self.target.parent.parent / "shadow"
        shutil.copytree(self.kwargs["corpus"], corpus)
        self.kwargs["corpus"] = corpus
        snapshot = next(corpus.glob("*.snapshot.json"))

        def change_input(revision):
            snapshot.write_bytes(snapshot.read_bytes() + b" ")
            return self.doc["checks"]

        self.review.side_effect = change_input
        with self.assertRaises(ValueError):
            self.read(self.doc)
        self.review.assert_called_once_with(self.kwargs["revision"])

    def test_reopen_both_architectures_and_common_inventory_after_review(self):
        paths = self.kwargs["receipts"]
        originals = [path.read_bytes() for path in paths]
        for field in ("sbom_sha256", "binary_sha256"):
            def change_receipts(revision):
                for path, raw in zip(paths, originals, strict=True):
                    item = json.loads(raw)
                    if field == "sbom_sha256" or item["arch"] != platform.machine():
                        item[field] = "7" * 64
                    path.write_text(json.dumps(item))
                return self.doc["checks"]

            self.review.side_effect = change_receipts
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.read(self.doc)
            for path, raw in zip(paths, originals, strict=True):
                path.write_bytes(raw)
        self.assertEqual(self.review.call_count, 2)

    def test_busy_or_changed_install(self):
        fd = os.open(self.target.parent, os.O_DIRECTORY)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX)
            with self.assertRaises(BlockingIOError):
                self.read(self.doc)
        finally:
            os.close(fd)
        self.target.unlink()
        self.target.write_bytes(b"different")
        self.target.chmod(0o500)
        with self.assertRaises(ValueError):
            self.read(self.doc)

    def test_ambiguous_or_unbounded_receipt(self):
        body = json.dumps(self.doc).encode()
        for data in (b'{"previous":"empty",' + body[1:], body.ljust(audit.LIMIT+1), b"{}"):
            with self.assertRaises(ValueError):
                audit.audit(data, **self.kwargs)
        self.review.assert_not_called()
