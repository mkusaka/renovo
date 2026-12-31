import fcntl
import hashlib
import io
import json
import os
from pathlib import Path
import runpy
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from activate import approved_policy, current, run_probe, switch


class Activation(unittest.TestCase):

    def test_main_cli_rejects_incomplete_evidence_before_any_probe(self):
        script = Path(__file__).with_name("activate.py")
        base = [str(script), "private-archive", "a" * 40, str(self.root), "--promote-main",
                "--expected-binary", self.first, "--approved-archive", "b" * 64]
        options = {"--approved-pair": "e" * 64, "--approved-sandbox-policy": "c" * 64, "--shadow-directory": "private-plans",
                   "--max-rss-kib": "65536", "--max-median-ms": "2000", "--approved-shadow": "d" * 64}
        before = set(self.root.iterdir())
        for included in (set(), {"--approved-sandbox-policy"}, *(set(options) - {k} for k in options)):
            argv = base + [arg for name in included for arg in (name, options[name])]
            source = io.BytesIO(b"private input")
            with self.subTest(options=included), patch("sys.argv", argv), patch("sys.stdin", buffer=source), \
                    patch("sys.stdout", io.StringIO()) as out, patch("sys.stderr", io.StringIO()) as err, \
                    patch("subprocess.Popen", side_effect=AssertionError("unexpected process")), \
                    patch("verify_candidates.check_pair", side_effect=AssertionError("archive access")), \
                    self.assertRaises(SystemExit) as exit_status:
                runpy.run_path(str(script), run_name="__main__")
            self.assertEqual(exit_status.exception.code, 1)
            self.assertEqual(out.getvalue(), "")
            if included == set(options) - {"--approved-pair"}:
                self.assertEqual(err.getvalue(),
                                 "Missing, invalid or unmatched approved pair digest. Activation not started.\n")
            else:
                self.assertEqual(err.getvalue(), "Activation unconfirmed. Inspect current before retrying.\n")
            self.assertEqual(source.tell(), 0)
            self.assertEqual(set(self.root.iterdir()), before)
            self.assertEqual(current(self.root), self.first)

    def test_main_promotion_rechecks_after_both_probes_under_lock(self):
        from activate import switch_stream

        key = hashlib.sha256(b"new").hexdigest()
        revision = "b" * 40
        steps = []

        def attempt(policy=True, shadow=True):
            return switch_stream(self.root, self.first, io.BytesIO(b"new"), 3, key,
                                 policy=policy, shadow=shadow, promote=revision)

        def final_check(observed):
            self.assertEqual(observed, revision)
            self.assertEqual(current(self.root), self.first)
            with self.assertRaises(BlockingIOError):
                switch(self.root, self.first, b"concurrent")
            steps.append("main")
            return {"revision": revision, "runs": {"ci.yml": 123}}

        with patch("activate.service_uid", return_value=1000), \
                patch("activate.validate_deployment", side_effect=lambda *_: steps.append("sandbox")), \
                patch("rollout_shadow.validate", side_effect=lambda *_: steps.append("shadow")), \
                patch("release_checks.check", side_effect=ValueError) as check:
            for policy, shadow in [(None, None), (None, True), (True, None)]:
                with self.assertRaises(ValueError):
                    attempt(policy, shadow)
            self.assertFalse((self.root / key).exists())
            check.assert_not_called()
            with self.assertRaises(ValueError):
                attempt()
            self.assertEqual(steps, ["sandbox", "shadow"])
            check.assert_called_once_with(revision)
            self.assertEqual(current(self.root), self.first)
            self.assertFalse(list(self.root.glob("pending-*")))
            steps.clear()
            check.side_effect = final_check
            result = attempt()
            self.assertEqual(steps, ["sandbox", "shadow", "main"])
            self.assertEqual(result["checks"]["revision"], revision)
            self.assertEqual(current(self.root), key)

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.first = switch(self.root, "empty", b"first")["current"]

    def test_streaming_activation_verifies_before_linking(self):
        from activate import switch_stream

        data = b"a" * 131073
        digest = hashlib.sha256(data).hexdigest()
        for invalid in (data[:-1], data + b"x", data[:-1] + b"x"):
            with self.assertRaises(ValueError):
                switch_stream(self.root, self.first, io.BytesIO(invalid), len(data), digest)
            self.assertFalse((self.root / digest).exists())
            self.assertFalse(list(self.root.glob("staging-*")))
            self.assertEqual(current(self.root), self.first)

        class Bounded(io.BytesIO):
            def read(self, n=-1):
                if not 0 < n <= 65536:
                    raise AssertionError("unbounded read")
                return super().read(min(8191, n))

        switch_stream(self.root, self.first, Bounded(data), len(data), digest)
        self.assertEqual(current(self.root), digest)
        self.assertEqual((self.root / digest).read_bytes(), data)
        with patch("activate.os.link", side_effect=AssertionError("reinstalled")):
            switch_stream(self.root, digest, io.BytesIO(), len(data), digest)

    def test_reversible(self):
        second = switch(self.root, self.first, b"second")
        self.assertEqual(second["previous"], self.first)
        with self.assertRaises(ValueError):
            switch(self.root, self.first, b"third")
        self.assertEqual((self.root / "current").read_bytes(), b"second")
        self.assertEqual(switch(self.root, second["current"], b"first")["current"], self.first)
        self.assertEqual(switch(self.root, self.first, b"first")["previous"], self.first)

    def test_cannot_replace_unknown_or_linked_files(self):
        key = hashlib.sha256(b"second").hexdigest()
        (self.root / key).symlink_to(self.first)
        with self.assertRaises(ValueError):
            switch(self.root, self.first, b"second")
        self.assertEqual(current(self.root), self.first)
        (self.root / self.first).chmod(0o700)
        with self.assertRaises(ValueError):
            switch(self.root, self.first, b"third")

    def test_exclusive_and_private(self):
        fd = os.open(self.root, os.O_DIRECTORY)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX)
            with self.assertRaises(BlockingIOError):
                switch(self.root, self.first, b"second")
        finally:
            os.close(fd)
        self.root.chmod(0o750)
        with self.assertRaises(ValueError):
            switch(self.root, self.first, b"second")

    def test_interrupted_selector_reuses_only_the_exact_private_link(self):
        key = hashlib.sha256(b"second").hexdigest()
        pending = self.root / ("pending-" + key)
        unrelated = self.root / ("pending-" + "a" * 32)
        unrelated.symlink_to(key)
        pending.write_bytes(b"unrelated")
        with self.assertRaises(ValueError):
            switch(self.root, self.first, b"second")
        self.assertEqual(pending.read_bytes(), b"unrelated")
        pending.unlink()
        for name in (self.first, "./" + key, "absent"):
            pending.symlink_to(name)
            with self.assertRaises(ValueError):
                switch(self.root, self.first, b"second")
            self.assertEqual(os.readlink(pending), name)
            self.assertEqual(current(self.root), self.first)
            pending.unlink()
        pending.symlink_to(key)
        alias = self.root / "alias"
        os.link(pending, alias, follow_symlinks=False)
        with self.assertRaises(ValueError):
            switch(self.root, self.first, b"second")
        self.assertTrue(os.path.samestat(alias.lstat(), pending.lstat()))
        alias.unlink()
        marker = pending.lstat()
        with patch("activate.os.replace", side_effect=OSError):
            with self.assertRaises(OSError):
                switch(self.root, self.first, b"second")
        self.assertTrue(os.path.samestat(marker, pending.lstat()))
        self.assertEqual(current(self.root), self.first)
        self.assertEqual(switch(self.root, self.first, b"second")["current"], key)
        self.assertTrue(os.path.samestat(marker, (self.root / "current").lstat()))
        self.assertFalse(pending.is_symlink())
        self.assertEqual(os.readlink(unrelated), key)

    def test_interrupted_change(self):
        with patch("activate.os.replace", side_effect=OSError):
            with self.assertRaises(OSError):
                switch(self.root, self.first, b"second")
        self.assertEqual(current(self.root), self.first)
        self.assertFalse(list(self.root.glob("pending-*")))
        self.assertEqual(switch(self.root, self.first, b"second")["previous"], self.first)

    def test_unconfirmed_directory_sync_must_be_retried_without_renaming(self):
        second = hashlib.sha256(b"second").hexdigest()
        sync = os.fsync
        for previous, selected, data in [(self.first, second, b"second"), (second, self.first, b"first")]:
            with self.subTest(selected=selected):
                def fail_after_rename(fd):
                    if current(self.root) == selected:
                        self.assertTrue(os.path.samestat(os.fstat(fd), self.root.stat()))
                        raise OSError("directory sync unavailable")
                    sync(fd)

                with patch("activate.os.fsync", side_effect=fail_after_rename):
                    with self.assertRaises(OSError):
                        switch(self.root, previous, data)
                    self.assertEqual(current(self.root), selected)
                    with self.assertRaises(ValueError):
                        switch(self.root, previous, data)
                    with patch("activate.os.replace", side_effect=AssertionError("unexpected rename")):
                        with self.assertRaises(OSError):
                            switch(self.root, selected, data)
                with patch("activate.os.fsync", wraps=sync) as retried:
                    receipt = switch(self.root, selected, data)
                retried.assert_called_once()
                self.assertEqual(receipt, {"previous": selected, "current": selected})
                self.assertFalse(list(self.root.glob("pending-*")))

    def test_plain_activation_rechecks_the_previous_pointer_after_staging(self):
        from activate import switch_stream

        second = switch(self.root, self.first, b"second")["current"]
        root, first = self.root, self.first

        class Changed(io.BytesIO):
            def read(self, n):
                if not self.tell():
                    (root / "replacement").symlink_to(first)
                    os.replace(root / "replacement", root / "current")
                return super().read(n)

        digest = hashlib.sha256(b"third").hexdigest()
        with self.assertRaises(ValueError):
            switch_stream(root, second, Changed(b"third"), 5, digest)
        self.assertEqual(current(root), first)
        self.assertFalse(list(root.glob("pending-*")))

    def test_pointer_change_during_sync_cannot_produce_a_success_receipt(self):
        sync = os.fsync
        second = switch(self.root, self.first, b"second")["current"]

        def moved(fd):
            sync(fd)
            (self.root / "replacement").symlink_to(self.first)
            os.replace(self.root / "replacement", self.root / "current")

        with patch("activate.os.fsync", side_effect=moved), self.assertRaises(ValueError):
            switch(self.root, second, b"second")
        self.assertEqual(current(self.root), self.first)

    def test_stable_link_does_not_acknowledge_an_invalid_target_after_sync(self):
        sync = os.fsync
        for retry in (False, True):
            for change in ("replace", "missing", "extra-link"):
                with self.subTest(retry=retry, change=change), tempfile.TemporaryDirectory() as work:
                    root = Path(work)
                    selected = switch(root, "empty", b"first")["current"]
                    previous = selected if retry else switch(root, selected, b"second")["current"]

                    def alter(fd):
                        sync(fd)
                        self.assertTrue(os.path.samestat(os.fstat(fd), root.stat()))
                        self.assertEqual(os.readlink(root / "current"), selected)
                        target = root / selected
                        if change == "missing":
                            target.unlink()
                        elif change == "extra-link":
                            os.link(target, root / "alias")
                        else:
                            replacement = root / "replacement"
                            replacement.write_bytes(b"other")
                            replacement.chmod(0o500)
                            os.replace(replacement, target)

                    with patch("activate.os.fsync", side_effect=alter) as observed:
                        with self.assertRaises((OSError, ValueError)):
                            switch(root, previous, b"first")
                        observed.assert_called_once()
                    self.assertEqual(os.readlink(root / "current"), selected)
                    with self.assertRaises((OSError, ValueError)):
                        current(root)

    def test_process_loss_at_link_and_rename_boundaries(self):
        import sys

        program = """
import os, sys
from pathlib import Path
from unittest.mock import patch
from activate import switch
original = getattr(os, sys.argv[3])
def stop_after(*args):
    original(*args)
    os._exit(71)
import errno
with patch("activate.open_unnamed", side_effect=OSError(errno.EOPNOTSUPP, "unsupported")), patch("activate.os." + sys.argv[3], side_effect=stop_after):
    switch(Path(sys.argv[1]), sys.argv[2], b"second")
"""
        second = hashlib.sha256(b"second").hexdigest()
        for operation in ("link", "replace"):
            child = subprocess.run([sys.executable, "-B", "-c", program, str(self.root),
                                    self.first, operation], cwd=Path(__file__).parent,
                                   capture_output=True, timeout=15)
            self.assertEqual(child.returncode, 71)
            observed = current(self.root)
            self.assertEqual(observed, self.first if operation == "link" else second)
            if operation == "link":
                self.assertEqual((self.root / second).stat().st_nlink, 2)
            else:
                with self.assertRaises(ValueError):
                    switch(self.root, self.first, b"second")
            self.assertEqual(switch(self.root, observed, b"second")["current"], second)
            self.assertEqual((self.root / second).stat().st_nlink, 1)
            self.assertFalse(list(self.root.glob("staging-*")))
            self.assertEqual(switch(self.root, second, b"first")["current"], self.first)

    def test_staging_recovery_sync_failure_is_safe_to_retry(self):
        binary = b"second"
        selected = hashlib.sha256(binary).hexdigest()
        target = self.root / selected
        staging = self.root / ("staging-" + "a" * 32)
        target.write_bytes(binary)
        target.chmod(0o500)
        os.link(target, staging)
        self.assertEqual(target.stat().st_nlink, 2)

        def fail_after_unlink(fd):
            self.assertTrue(os.path.samestat(os.fstat(fd), self.root.stat()))
            self.assertFalse(staging.exists())
            self.assertEqual(target.stat().st_nlink, 1)
            self.assertEqual(current(self.root), self.first)
            raise OSError("staging recovery sync unavailable")

        with patch("activate.os.fsync", side_effect=fail_after_unlink) as sync:
            with self.assertRaisesRegex(OSError, "staging recovery sync unavailable"):
                switch(self.root, self.first, binary)
        sync.assert_called_once()
        self.assertEqual(current(self.root), self.first)
        self.assertEqual(target.read_bytes(), binary)
        self.assertFalse(list(self.root.glob("pending-*")))

        self.assertEqual(switch(self.root, self.first, binary),
                         {"previous": self.first, "current": selected})
        with patch("activate.os.replace", side_effect=AssertionError("unexpected rename")):
            self.assertEqual(switch(self.root, selected, binary),
                             {"previous": selected, "current": selected})

    def test_unrelated_hard_link_is_not_recovered(self):
        second = self.root / hashlib.sha256(b"second").hexdigest()
        second.write_bytes(b"second")
        second.chmod(0o500)
        os.link(second, self.root / "retained")
        decoy = self.root / ("staging-" + "a" * 32)
        decoy.symlink_to(second)
        with self.assertRaises(ValueError):
            switch(self.root, self.first, b"second")
        self.assertEqual(current(self.root), self.first)
        self.assertTrue(decoy.is_symlink())
        self.assertEqual(second.stat().st_nlink, 2)

    def test_streaming_allocation_budget(self):
        import random
        import tracemalloc
        from activate import activate
        from package import assemble
        from verify_preview import MACHINES

        revision = "c" * 40
        size = (8 << 20) + 1
        for arch, machine in MACHINES.items():
            directory = self.root / ("renovo-linux-" + arch)
            directory.mkdir()
            header = b"\x7fELF\x02\x01\x01" + bytes(9) + b"\x03\x00" + machine.to_bytes(2, "little")
            # Exercise both a large compressed input and a large expansion.
            body = (random.Random(42).randbytes(size - len(header)) if arch == "x86_64"
                    else bytes(size - len(header)))
            data = assemble(header + body, Path("Cargo.lock").read_text(),
                            Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
            (directory / "renovo.tar.gz").write_bytes(data)
            digest = hashlib.sha256(data).hexdigest()
            (directory / "SHA256SUMS").write_text(digest + "  renovo.tar.gz\n")
            if arch == "x86_64":
                approved = digest

        with patch("activate.platform.machine", return_value="x86_64"), \
             patch("activate.reviewed_checkout"), \
             patch("verify_candidates.authenticate", return_value={(101, 2)}):
            tracing = tracemalloc.is_tracing()
            if not tracing:
                tracemalloc.start()
            try:
                tracemalloc.reset_peak()
                baseline = tracemalloc.get_traced_memory()[0]
                activate(self.root, revision, self.root, self.first, approved)
                peak = tracemalloc.get_traced_memory()[1] - baseline
            finally:
                if not tracing:
                    tracemalloc.stop()
        self.assertLess(peak, 6 << 20)
        self.assertEqual((self.root / "current").stat().st_size, size)

    def test_both_attestations_before_activation_and_replay(self):
        from activate import activate
        from test_verify_candidates import Pair

        pair = Pair("test_pair_checks_each_claim_and_machine")
        pair.setUp()
        self.addCleanup(pair.doCleanups)
        archive = pair.root / "renovo-linux-x86_64" / "renovo.tar.gz"
        approved = hashlib.sha256(archive.read_bytes()).hexdigest()

        with patch("activate.platform.machine", return_value="x86_64"), \
             patch("activate.reviewed_checkout"), \
             patch("verify_candidates.authenticate", return_value={(101, 2)}) as authenticate:
            args = (pair.root, pair.revision, self.root, self.first, approved)
            with patch("activate.validate_deployment") as probe:
                policy = (b"synthetic-policy", 1, 1001)
                with patch("activate.reviewed_checkout", side_effect=[None, ValueError()]):
                    with self.assertRaises(ValueError):
                        activate(*args, policy=policy)
                probe.assert_not_called()
                self.assertEqual(current(self.root), self.first)
                authenticate.reset_mock()
                authenticate.side_effect = [None, ValueError()]
                with self.assertRaises(ValueError):
                    activate(*args, policy=policy)
                self.assertEqual(current(self.root), self.first)
                authenticate.side_effect = None
                with self.assertRaises(ValueError):
                    activate(*args[:-1], "0"*64, policy=policy)
                self.assertEqual(current(self.root), self.first)
                changed = activate(*args)
                self.assertNotIn("signed_pair", changed)
                probe.assert_not_called()
            self.assertNotEqual(changed["current"], self.first)
            self.assertEqual(current(self.root), changed["current"])
            with self.assertRaises(ValueError):
                activate(*args)

    def test_promotion_receipt_binds_approvals_without_private_inputs(self):
        from activate import activate
        from test_verify_candidates import Pair

        pair = Pair("test_pair_checks_each_claim_and_machine")
        pair.setUp()
        self.addCleanup(pair.doCleanups)
        archive = pair.root / "renovo-linux-x86_64" / "renovo.tar.gz"
        approved = hashlib.sha256(archive.read_bytes()).hexdigest()
        policy = (b"private-settings", 1, 1001)
        shadow = (self.root / "private-corpus", 1234, 567, "d" * 64)

        expected_pair = {arch: hashlib.sha256(
            (pair.root / ("renovo-linux-" + arch) / "renovo.tar.gz").read_bytes()).hexdigest()
            for arch in ("x86_64", "aarch64")}
        summary = dict(revision=pair.revision, sha256=expected_pair, signing_run=dict(id=101, attempt=2))

        def pin(report):
            return hashlib.sha256((json.dumps(report, sort_keys=True) + "\n").encode()).hexdigest()

        # There is another signature for the same bytes. The reviewed
        # attempt must be selected without automatically choosing a newer one.
        with patch("activate.platform.machine", return_value="x86_64"), \
             patch("activate.reviewed_checkout"), \
             patch("verify_candidates.authenticate", return_value={(101, 2), (102, 1)}), \
             patch("activate.service_uid", return_value=1001), patch("activate.validate_deployment") as probe, \
             patch("rollout_shadow.validate", return_value={"cases": 3, "peak_rss_kib": 101}), \
             patch("release_checks.check", return_value={"revision": pair.revision}) as checks:
            for invalid in (None, "0" * 64, "A" * 64,
                            pin(dict(summary, sha256=dict(expected_pair, aarch64="c" * 64))),
                            pin(dict(summary, revision="f" * 40)),
                            pin(dict(summary, signing_run=dict(id=101, attempt=1)))):
                with self.assertRaises(ValueError):
                    activate(pair.root, pair.revision, self.root, self.first, approved,
                             policy=policy, shadow=shadow, promote_main=True, approved_pair=invalid)
                self.assertEqual(current(self.root), self.first)
                probe.assert_not_called()
                checks.assert_not_called()
            result = activate(pair.root, pair.revision, self.root, self.first, approved,
                              policy=policy, shadow=shadow, promote_main=True, approved_pair=pin(summary))
        self.assertEqual(result["signed_pair"], {"revision": pair.revision, "sha256": expected_pair,
                                                 "signing_run": {"id": 101, "attempt": 2}})
        self.assertEqual(result["signed_pair"]["revision"], result["checks"]["revision"])
        self.assertEqual(result["shadow"], {"cases": 3, "peak_rss_kib": 101})
        self.assertEqual(result["evidence"], {
            "schema": 1, "arch": "x86_64", "archive_sha256": approved,
            "policy_sha256": hashlib.sha256(policy[0]).hexdigest(),
            "shadow_sha256": shadow[3], "max_rss_kib": 1234, "max_median_ms": 567,
        })
        self.assertNotIn("private", json.dumps(result))
        self.assertEqual(current(self.root), result["current"])

    def test_sandbox_policy_is_bounded_pinned_and_service_owned(self):
        def checked(data):
            return approved_policy(io.BytesIO(data), hashlib.sha256(data).hexdigest())

        data = json.dumps({"schema": 1, "service_uid": 1001,
                           "runtime": {"managers": {"npm": {}, "cargo": {}}}}).encode()
        with patch("activate.service_uid", return_value=1001):
            self.assertEqual(checked(data), (data, 2, 1001))
            with self.assertRaises(ValueError):
                approved_policy(io.BytesIO(data + b"\n"), hashlib.sha256(data).hexdigest())
            for invalid in [data + b" " * 65536, data.replace(b"1001", b"2002"),
                            data.replace(b'"npm"', b'"cargo"'), b"{}"]:
                with self.assertRaises(ValueError):
                    checked(invalid)
        with patch("activate.os.getuid", return_value=0), patch("activate.os.geteuid", return_value=0):
            with self.assertRaises(ValueError):
                checked(data.replace(b"1001", b"0"))

    @patch("activate.service_uid", return_value=1001)
    def test_pinned_policy_requires_integer_schema_one_and_finite_values(self, _service):
        def validate(raw):
            return approved_policy(io.BytesIO(raw), hashlib.sha256(raw).hexdigest())

        policy = (b'{"schema":1,"service_uid":1001,"runtime":{"schema":1,'
                  b'"managers":{"npm":{"memory_mib":128}}}}')
        self.assertEqual(validate(policy), (policy, 1, 1001))
        for schema in (b"true", b"false", b"null", b'"1"', b"1.0", b"1e0", b"0", b"2"):
            with self.subTest(schema=schema), self.assertRaises(ValueError):
                validate(policy.replace(b'"schema":1', b'"schema":' + schema, 1))
        for invalid in (b"NaN", b"Infinity", b"-Infinity", b"1e9999", b"-1e9999"):
            with self.subTest(nested_number=invalid), self.assertRaises(ValueError):
                validate(policy.replace(b"128", invalid))

    @patch("activate.service_uid", return_value=1001)
    def test_authenticated_candidate_is_checked_before_switch(self, _service):
        policy = (b"synthetic-policy", 2, 1001)
        output = b'{"schema":1,"offline":true,"profiles_checked":2}'
        selected = hashlib.sha256(b"candidate").hexdigest()

        def probe(argv, **options):
            self.assertEqual(current(self.root), self.first)
            self.assertEqual(argv, [str(self.root.resolve() / selected), "sandbox-check", "--policy"])
            self.assertEqual(options["env"], {"PATH": "/usr/bin:/bin", "HOME": "/",
                                              "XDG_RUNTIME_DIR": "/"})
            self.assertEqual(options["input"], policy[0])
            self.assertEqual(options["timeout"], 1900)
            return output

        with patch.dict(os.environ, {"HOME": "/", "XDG_RUNTIME_DIR": "/",
                                    "TOKEN": "synthetic"}, clear=True), \
                patch("activate.run_probe", side_effect=probe) as run:
            with self.assertRaises(ValueError):
                switch(self.root, "empty", b"candidate", policy=policy)
            run.assert_not_called()
            result = switch(self.root, self.first, b"candidate", policy=policy)
            self.assertEqual(result["current"], selected)
            run.assert_called_once()

    @patch("activate.service_uid", return_value=1001)
    def test_failed_or_partial_probe_preserves_the_active_binary(self, _service):
        policy = (b"synthetic-policy", 1, 1001)
        valid = b'{"schema":1,"offline":true,"profiles_checked":1}'
        failures = [subprocess.TimeoutExpired("probe", 1), subprocess.CalledProcessError(1, "probe")]
        for reply in [b"", b"{}", b"x" * 257, valid.replace(b"true", b"1"),
                      valid.replace(b":1}", b":true}"), valid.replace(b":1}", b":2}"),
                      valid.replace(b":1}", b':2,"profiles_checked":1}'),
                      valid.replace(b":1}", b':1,"unexpected":"synthetic"}')]:
            failures.append(reply)
        with patch.dict(os.environ, {}, clear=True):
            for failure in failures:
                with patch("activate.run_probe", side_effect=[failure]), \
                        self.assertRaises((ValueError, subprocess.SubprocessError)):
                    switch(self.root, self.first, b"candidate", policy=policy)
                self.assertEqual(current(self.root), self.first)
                self.assertFalse(list(self.root.glob("pending-*")))

    @patch("activate.service_uid", return_value=1001)
    def test_candidate_rechecked_after_probe(self, _service):
        def changed(argv, **options):
            Path(argv[0]).chmod(0o700)
            return b'{"schema":1,"offline":true,"profiles_checked":1}'

        with patch.dict(os.environ, {}, clear=True), \
                patch("activate.run_probe", side_effect=changed), self.assertRaises(ValueError):
            switch(self.root, self.first, b"candidate", policy=(b"synthetic-policy", 1, 1001))
        self.assertEqual(current(self.root), self.first)

    def test_probe_bounds_and_session(self):
        import sys
        def execute(script):
            return run_probe([sys.executable, "-I", "-c", script],
                             input=b"x" * 65536, env={}, timeout=5)
        self.assertEqual(execute("""import os, sys
assert os.getcwd() == "/" and os.getpid() == os.getsid(0)
assert sys.stdin.buffer.read() == b"x" * 65536
sys.stdout.buffer.write(b"x" * 256)
"""), b"x" * 256)
        for script in ("print('x' * 257)", "import sys; print('error', file=sys.stderr)"):
            with self.assertRaises(ValueError):
                execute("import sys; sys.stdin.buffer.read(); " + script)

    def test_timeout_stops_attached_helper_holding_a_pipe(self):
        import sys
        import time
        marker = self.root / "helper"
        # The leader exits while its helper retains the output pipe.
        # A disposable advisory lock shows when that helper is gone.
        script = """import fcntl, os, sys, time
sys.stdin.buffer.read()
if os.fork() == 0:
    with open(sys.argv[1], 'xb') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        time.sleep(15)
"""
        with self.assertRaises(subprocess.TimeoutExpired):
            run_probe([sys.executable, "-I", "-c", script, str(marker)],
                      input=b"test", env={}, timeout=2)
        with marker.open("rb") as lock:
            until = time.monotonic() + 3
            while True:
                try:
                    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    break
                except BlockingIOError:
                    self.assertLess(time.monotonic(), until)
                    time.sleep(0.02)
