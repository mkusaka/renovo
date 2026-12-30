import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from activate import current, switch
from rollout_shadow import HASH_CHUNK, bind, inspect, inventory


class RolloutShadow(unittest.TestCase):
    def setUp(self):
        work = TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.data = self.root / "plans"
        self.data.mkdir()
        self.snapshot = self.data / "case.snapshot.json"
        self.ref = self.data / "case.reference.json"
        self.snapshot.write_bytes(b"{}")
        self.ref.write_bytes(b'{"supplied":true}')
        self.approved = inspect(self.data, 2000, 2)["sha256"]
        self.spec = (self.data, 2000, 2, self.approved)
        self.before = switch(self.root, "empty", b"first")["current"]

    @patch("rollout_shadow.audit")
    def test_maxima_can_come_from_different_cases(self, audit):
        from rollout_shadow import validate

        (self.data / "two.snapshot.json").write_bytes(b"{}")
        (self.data / "two.reference.json").write_bytes(b"{}")
        good = dict(warnings=0, differences=0, over_budget=False)
        audit.side_effect = [{**good, "peak_rss_kib": 100, "median_ms": 0.25},
                             {**good, "peak_rss_kib": 80, "median_ms": 1.25}]
        approved = inspect(self.data, 2000, 2)
        result = validate(self.root / "current", (self.data, 2000, 2, approved["sha256"]))
        self.assertEqual(result, {**approved, "peak_rss_kib": 100, "slowest_median_ms": 1.25})

    def test_reject_partial_or_linked_corpus(self):
        self.ref.unlink()
        with self.assertRaises(ValueError):
            inspect(self.data, 2000, 2)
        self.ref.symlink_to(self.snapshot)
        with self.assertRaises(ValueError):
            inspect(self.data, 2000, 2)

    def test_streamed_inventory_preserves_replay_fingerprint(self):
        reference = self.ref.read_bytes()
        for size in (HASH_CHUNK - 1, HASH_CHUNK, HASH_CHUNK + 1, HASH_CHUNK * 3):
            with self.subTest(size=size):
                data = b" " * (size - 2) + b"{}"
                self.snapshot.write_bytes(data)
                _, pins = inventory(self.data, 2000, 2)
                self.assertEqual(pins, [bind(data, reference)])

    @patch("rollout_shadow.MAX_ENTRIES", 3)
    def test_inventory_limits_unrelated_entries_too(self):
        (self.data / "notes").touch()
        self.assertEqual(inspect(self.data, 2000, 2)["sha256"], self.approved)
        (self.data / "extra").touch()
        with self.assertRaises(ValueError):
            inspect(self.data, 2000, 2)

    @patch("activate.service_uid", return_value=1001)
    @patch("rollout_shadow.audit")
    def test_files_limits_and_failures_are_bound_to_activation(self, audit, _uid):
        for spec in [(self.data, 2001, 2, self.approved), (self.data, 2000, 3, self.approved)]:
            with self.assertRaises(ValueError):
                switch(self.root, self.before, b"candidate", shadow=spec)
        for path in (self.snapshot, self.ref):
            original = path.read_bytes()
            path.write_bytes(original + b" ")
            with self.assertRaises(ValueError):
                switch(self.root, self.before, b"candidate", shadow=self.spec)
            path.write_bytes(original)
        audit.assert_not_called()
        good = dict(warnings=0, differences=0, over_budget=False, peak_rss_kib=32, median_ms=0.5)
        for key in ("warnings", "differences", "over_budget"):
            audit.return_value = {**good, key: 1}
            with self.assertRaises(ValueError):
                switch(self.root, self.before, b"candidate", shadow=self.spec)
            self.assertEqual(current(self.root), self.before)
        audit.return_value = good
        result = switch(self.root, self.before, b"candidate", shadow=self.spec)
        self.assertNotEqual(self.before, result["current"])
        self.assertTrue(os.path.samefile(self.root / "current", audit.call_args.args[2]))

    def test_reject_linked_parent_and_linked_root(self):
        corpus_link = self.root / "alias"
        corpus_link.symlink_to(self.data, target_is_directory=True)
        parent_link = self.root / "parent-alias"
        parent_link.symlink_to(self.root, target_is_directory=True)
        for path in (corpus_link, parent_link / self.data.name):
            with self.subTest(path=path.name), self.assertRaises((OSError, ValueError)):
                inspect(path, 2000, 2)

    def test_reject_non_regular_empty_and_oversized_members_before_read(self):
        with patch("rollout_shadow.read_member") as read:
            for size in (0, (16 << 20) + 1):
                with self.ref.open("wb") as output:
                    output.truncate(size)
                with self.subTest(size=size), self.assertRaises(ValueError):
                    inspect(self.data, 2000, 2)
            self.ref.unlink()
            os.mkfifo(self.ref)
            with self.assertRaises(ValueError):
                inspect(self.data, 2000, 2)
            read.assert_not_called()

    def test_substituted_member_cannot_redirect_or_block_inspection(self):
        original = self.ref.read_bytes()
        replacement = self.root / "replacement"
        replacement.write_bytes(original)
        real_open = os.open

        def substitute(path, flags, **kwargs):
            if path == self.ref.name:
                self.assertTrue(flags & os.O_NOFOLLOW)
                self.assertTrue(flags & os.O_NONBLOCK)
                self.assertIn("dir_fd", kwargs)
                self.ref.unlink()
                if mode == "fifo":
                    os.mkfifo(self.ref)
                elif mode == "link":
                    self.ref.symlink_to(replacement)
                else:
                    os.link(replacement, self.ref)
            return real_open(path, flags, **kwargs)

        for mode in ("fifo", "link", "same bytes"):
            with self.subTest(mode=mode), patch("rollout_shadow.os.open", side_effect=substitute), \
                    self.assertRaises((OSError, ValueError)):
                inspect(self.data, 2000, 2)
            self.ref.unlink()
            self.ref.write_bytes(original)

    @patch("activate.service_uid", return_value=1001)
    @patch("rollout_shadow.audit")
    def test_corpus_must_still_match_after_final_audit(self, audit, _uid):
        original = self.ref.read_bytes()

        def change_after_read(*_args):
            if mode == "missing":
                self.ref.unlink()
            else:
                self.ref.write_bytes(original + b" ")
            return dict(warnings=0, differences=0, over_budget=False, peak_rss_kib=32, median_ms=0.5)

        audit.side_effect = change_after_read
        for mode in ("missing", "changed"):
            with self.subTest(mode=mode):
                audit.reset_mock()
                with self.assertRaises(ValueError):
                    switch(self.root, self.before, b"candidate", shadow=self.spec)
                audit.assert_called_once()
                self.assertEqual(current(self.root), self.before)
                self.assertFalse(list(self.root.glob("pending-*")))
                self.ref.write_bytes(original)

    @patch("activate.service_uid", return_value=1001)
    @patch("rollout_shadow.audit")
    def test_shadow_swap_on_second_pass_leaves_previous_binary_active(self, audit, _uid):
        real_open = os.open
        substitute = self.root / "identical"
        substitute.write_bytes(self.snapshot.read_bytes())
        observed = 0

        def change(path, flags, **kwargs):
            nonlocal observed
            if path == self.snapshot.name:
                observed += 1
                if observed == 2:
                    self.snapshot.unlink()
                    self.snapshot.symlink_to(substitute)
            return real_open(path, flags, **kwargs)

        with patch("rollout_shadow.os.open", side_effect=change), self.assertRaises((OSError, ValueError)):
            switch(self.root, self.before, b"candidate", shadow=self.spec)
        self.assertEqual(observed, 2)
        self.assertEqual(current(self.root), self.before)
        audit.assert_not_called()
