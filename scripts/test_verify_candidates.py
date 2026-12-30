import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from package import assemble
from verify_preview import verify
import verify_candidates as candidate


def verified(run=101, attempt=2, revision="a" * 40, **fields):
    workflow = "https://github.com/mkusaka/renovo/.github/workflows/candidate.yml@refs/heads/main"
    cert = dict(sourceRepositoryIdentifier="1516288288", buildTrigger="workflow_dispatch",
                buildConfigURI=workflow, buildSignerURI=workflow, buildConfigDigest=revision, buildSignerDigest=revision,
                runInvocationURI=f"https://github.com/mkusaka/renovo/actions/runs/{run}/attempts/{attempt}")
    cert.update(fields)
    return dict(verificationResult=dict(signature=dict(certificate=cert)))


class Pair(unittest.TestCase):
    revision = "a" * 40

    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        for arch, machine in candidate.MACHINES.items():
            self.create(arch, machine)

    def create(self, arch, machine):
        directory = self.root / ("renovo-linux-" + arch)
        directory.mkdir(exist_ok=True)
        binary = b"\x7fELF\x02\x01\x01" + bytes(9) + b"\x03\x00" + machine.to_bytes(2, "little")
        data = assemble(binary, Path("Cargo.lock").read_text(),
                        Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
        (directory / "renovo.tar.gz").write_bytes(data)
        (directory / "SHA256SUMS").write_text(hashlib.sha256(data).hexdigest() + "  renovo.tar.gz\n")
        return binary

    @patch("verify_candidates.subprocess.run")
    def test_pair_checks_each_claim_and_machine(self, run):
        run.return_value.stdout = json.dumps([verified()]).encode()
        report = candidate.check(self.root, self.revision)
        self.assertEqual(set(report["sha256"]), set(candidate.MACHINES))
        self.assertEqual(report["signing_run"], dict(id=101, attempt=2))
        self.assertEqual(run.call_count, 2)
        for call in run.call_args_list:
            args = call.args[0]
            self.assertEqual(args[args.index("--source-digest") + 1], self.revision)
            self.assertIn("--deny-self-hosted-runners", args)
            self.assertIn("refs/heads/main", args)
            self.assertIn("mkusaka/renovo/.github/workflows/candidate.yml", args)
            self.assertTrue(call.kwargs["check"])
        self.create("aarch64", 62)
        with self.assertRaises(ValueError):
            candidate.check(self.root, self.revision)

    @patch("verify_candidates.authenticate", return_value={(101, 2)})
    def test_trailing_data_rejected_after_both_attestations(self, authenticate):
        directory = self.root / "renovo-linux-aarch64"
        path = directory / "renovo.tar.gz"
        changed = path.read_bytes() + b"\0"
        path.write_bytes(changed)
        (directory / "SHA256SUMS").write_text(hashlib.sha256(changed).hexdigest() + "  renovo.tar.gz\n")
        with self.assertRaises(ValueError):
            candidate.check(self.root, self.revision)
        self.assertEqual(authenticate.call_count, 2)

    @patch("verify_candidates.subprocess.run")
    def test_full_sha256_revision_is_forwarded_to_both_checks(self, run):
        for revision in ["0"*40, "0"*64, "a"*63, "f"*65, "B"*64, "1"*41]:
            with self.assertRaises(ValueError):
                candidate.check(self.root, revision)
        run.assert_not_called()
        revision = "bc"*32
        run.return_value.stdout = json.dumps([verified(revision=revision)]).encode()
        report = candidate.check(self.root, revision)
        self.assertEqual(report["revision"], revision)
        self.assertEqual(run.call_count, 2)
        for call in run.call_args_list:
            args = call.args[0]
            self.assertEqual(args[args.index("--source-digest") + 1], revision)

    def test_review_digest_binds_only_a_complete_hosted_pair(self):
        hashes = dict(aarch64="a" * 64, x86_64="b" * 64)
        row = dict(revision=self.revision, sha256=hashes, signing_run=dict(id=123, attempt=3))
        line = (json.dumps(row, sort_keys=True) + "\n").encode()
        expected = hashlib.sha256(line).hexdigest()
        for raw in (line, line.strip(), json.dumps(row, indent=2).encode(), line.replace(b"\n", b"\r\n")):
            self.assertEqual(candidate.review_digest(raw, self.revision), expected)
        for wrong in (dict(row, revision="c" * 40), dict(row, extra=True), dict(row, sha256={"aarch64": "a" * 64}),
                      dict(row, sha256=dict(hashes, aarch64=hashes["x86_64"])),
                      dict(row, sha256=dict(hashes, x86_64="A" * 64)),
                      dict(row, signing_run=dict(id=True, attempt=1)), dict(row, signing_run=dict(id=1, attempt=0)),
                      dict(row, signing_run=dict(id=1, attempt=2.0)), dict(row, signing_run=None)):
            with self.assertRaises(ValueError):
                candidate.review_digest(json.dumps(wrong).encode(), self.revision)
        for raw in (line + line, line + b" " * 4096, line.replace(b'"id":', b'"id": 8, "id":')):
            with self.assertRaises(ValueError):
                candidate.review_digest(raw, self.revision)

    def test_review_with_native_preview_receipts(self):
        paths, hashes, records = [], {}, []
        for arch in ("x86_64", "aarch64"):
            binary = self.create(arch, candidate.MACHINES[arch])
            directory = self.root / ("renovo-linux-" + arch)
            record = verify((directory / "renovo.tar.gz").read_bytes(),
                            (directory / "SHA256SUMS").read_bytes(), binary, (), arch)
            hashes[arch] = record["archive_sha256"]
            records.append(record)
            paths.append(self.root / (arch + ".json"))
            paths[-1].write_text(json.dumps(record) + "\n")
        row = dict(revision=self.revision, sha256=hashes, signing_run=dict(id=123, attempt=3))
        raw = json.dumps(row).encode()

        def review():
            return subprocess.run([sys.executable, "-B", candidate.__file__, "--review-digest",
                                   "--build-receipts", *paths, self.revision],
                                  input=raw, capture_output=True, timeout=15)

        result = review()
        self.assertEqual((result.returncode, result.stderr), (0, b""))
        self.assertEqual(result.stdout.decode(), candidate.pair_digest(row) + "\n")
        with self.assertRaises(ValueError):
            candidate.review_digest(raw, self.revision, receipts=paths[::-1])
        first, second = records
        for changed in [dict(schema=True), dict(arch="x86_64"), dict(extra=True),
                        dict(archive_sha256=first["archive_sha256"]),
                        dict(binary_sha256=first["binary_sha256"]), dict(sbom_sha256="d" * 64)]:
            paths[1].write_text(json.dumps(dict(second, **changed)))
            with self.assertRaises(ValueError):
                candidate.review_digest(raw, self.revision, receipts=paths)
        for invalid in [json.dumps(second) + " " * 4096, json.dumps(second) * 2,
                        json.dumps(second).replace('"schema":', '"schema": 1, "schema":')]:
            paths[1].write_text(invalid)
            with self.assertRaises(ValueError):
                candidate.review_digest(raw, self.revision, receipts=paths)
        result = review()
        self.assertEqual((result.returncode, result.stdout), (1, b""))
        self.assertIn(b"matching native build receipts", result.stderr)

    def test_only_certificate_claims_can_bind_a_signing_attempt(self):
        original = verified()["verificationResult"]["signature"]["certificate"]["runInvocationURI"]
        forged = dict(verificationResult=dict(statement=dict(predicate=dict(
            runDetails=dict(metadata=dict(invocationId=original))))))
        for row in [None, {}, [], forged, verified(sourceRepositoryIdentifier=1516288288),
                    verified(sourceRepositoryIdentifier="123"), verified(buildTrigger="push"),
                    verified(0), verified("01"), verified(101, 0), verified(runInvocationURI=None),
                    verified(runInvocationURI=original.replace("mkusaka", "another")),
                    verified(runInvocationURI=original + "/"), verified(runInvocationURI=original + "?q"),
                    verified(runInvocationURI=original.replace("https:", "http:"))]:
            with self.assertRaises(ValueError):
                candidate.invocations(json.dumps([verified(), row]).encode(), self.revision)
        for raw in (b"", b"[]", b"{}", b"[NaN]", b'{"x":1,"x":2}', b"[" * 8388609,
                    json.dumps([verified()] * 101).encode(),
                    json.dumps([verified()]).replace('"signature":', '"signature": {}, "signature":').encode()):
            with self.assertRaises(ValueError):
                candidate.invocations(raw, self.revision)
        self.assertEqual(candidate.invocations(json.dumps([verified(), verified()]).encode(), self.revision), {(101, 2)})

    def test_direct_dispatch_binds_both_workflow_identities(self):
        # The public gh direct and reusable workflow fixtures have different
        # relationships between these four certificate fields.
        row = verified()
        result = row["verificationResult"]
        cert = result["signature"]["certificate"]
        row["attestation"] = {"bundle": {}}
        result["statement"] = {"predicate": {"buildConfigURI": "ignored"}}
        self.assertEqual(candidate.invocations(json.dumps([row]).encode(), self.revision), {(101, 2)})
        for role in ("buildConfig", "buildSigner"):
            for suffix, mismatch in (("URI", candidate.WORKFLOW_URI.replace("candidate.yml", "other.yml")),
                                     ("URI", candidate.WORKFLOW_URI.replace("heads/main", "heads/next")),
                                     ("Digest", "b" * 40)):
                key = role + suffix
                expected = cert.pop(key)
                for value in (None, mismatch):
                    with self.subTest(key=key, value=value), self.assertRaises(ValueError):
                        if value is not None:
                            cert[key] = value
                        candidate.invocations(json.dumps([row]).encode(), self.revision)
                cert[key] = expected

    @patch("verify_candidates.subprocess.run")
    def test_common_attempt_is_required_before_archive_processing(self, run):
        def replies(*rows):
            return subprocess.CompletedProcess([], 0, json.dumps(list(rows)).encode(), b"")

        for other, run_scope in [(verified(102), None), (verified(101, 1), None),
                                 (verified(), (101, 1)), (verified(), (102, 3))]:
            run.side_effect = [replies(verified()), replies(other)]
            with patch("verify_candidates.check_contents") as inspect, self.assertRaises(ValueError):
                candidate.check(self.root, self.revision, run=run_scope)
            inspect.assert_not_called()
        for scope, shared in [(None, 104), ((101, 3), 101)]:
            run.side_effect = [replies(verified(104), verified(), verified(110)),
                               replies(verified(), verified(104), verified(111))]
            report = candidate.check(self.root, self.revision, run=scope)
            self.assertEqual(report["signing_run"], dict(id=shared, attempt=2))

    def test_hosted_pair_check_requires_dispatch_context(self):
        env = dict(GITHUB_ACTIONS="true", GITHUB_WORKFLOW_REF=candidate.WORKFLOW + "@refs/heads/main",
                   GITHUB_EVENT_NAME="workflow_dispatch", GITHUB_RUN_ID="101", GITHUB_RUN_ATTEMPT="3")
        with patch.dict(os.environ, env, clear=True):
            self.assertEqual(candidate.candidate_run(), (101, 3))
        for key in env.keys() - {"GITHUB_ACTIONS"}:
            with patch.dict(os.environ, {**env, key: ""}, clear=True), self.assertRaises(ValueError):
                candidate.candidate_run()

    def test_private_copies_are_scoped_to_verified_pair(self):
        with patch("verify_candidates.authenticate", return_value={(101, 2)}):
            with candidate.check_pair(self.root, self.revision) as (report, binaries, copies):
                self.assertEqual(set(binaries), set(candidate.MACHINES))
                self.assertEqual(len(set(copies.values())), 2)
                for arch, path in copies.items():
                    source = self.root / ("renovo-linux-" + arch) / path.name
                    source.write_bytes(b"replaced")
                    self.assertEqual(hashlib.sha256(path.read_bytes()).hexdigest(),
                                     report["sha256"][arch])
            self.assertFalse(any(path.exists() for path in copies.values()))

    @patch("verify_candidates.authenticate", return_value={(101, 2)})
    def test_both_inputs_are_frozen_before_first_authentication(self, authenticate):
        other = self.root / "renovo-linux-aarch64"

        def replace(*_):
            if authenticate.call_count == 1:
                (other / "SHA256SUMS").unlink()
                (other / "renovo.tar.gz").unlink()
            return {(101, 2)}

        authenticate.side_effect = replace
        report = candidate.check(self.root, self.revision)
        self.assertEqual(set(report["sha256"]), set(candidate.MACHINES))
        self.assertEqual(authenticate.call_count, 2)

    @patch("verify_candidates.authenticate", return_value={(101, 2)})
    def test_invalid_second_input_never_starts_authentication(self, authenticate):
        link = self.root / "indirect"
        link.symlink_to(self.root, target_is_directory=True)
        with self.assertRaises(OSError):
            candidate.check(link, self.revision)
        other = self.root / "renovo-linux-aarch64"
        for name in ("SHA256SUMS", "renovo.tar.gz"):
            item = other / name
            saved = other / "original"
            item.rename(saved)
            item.symlink_to(saved)
            with self.assertRaises(OSError):
                candidate.check(self.root, self.revision)
            item.unlink()
            os.mkfifo(item)
            with self.assertRaises(ValueError):
                candidate.check(self.root, self.revision)
            item.unlink()
            saved.rename(item)
        authenticate.assert_not_called()

    def test_directory_in_place_of_archive_does_not_leak_a_descriptor(self):
        with candidate.input_directory(self.root) as base:
            name = "renovo-linux-x86_64"
            fd = os.open(name, os.O_RDONLY | os.O_DIRECTORY, dir_fd=base)
            with patch("verify_candidates.os.open", return_value=fd), self.assertRaises(ValueError):
                with candidate.member(base, name, 64 << 20):
                    self.fail("directory accepted as a regular file")
            with self.assertRaises(OSError):
                os.fstat(fd)

    @patch("verify_candidates.authenticate", return_value={(101, 2)})
    def test_no_partial_verification(self, authenticate):
        with self.assertRaises(ValueError):
            candidate.check(self.root, "main")
        authenticate.assert_not_called()
        authenticate.side_effect = [None, subprocess.CalledProcessError(1, "gh")]
        with patch("verify_candidates.check_contents") as inspect:
            with self.assertRaises(subprocess.CalledProcessError):
                candidate.check(self.root, self.revision)
            inspect.assert_not_called()

    @patch("verify_candidates.authenticate", return_value={(101, 2)})
    def test_first_private_archive_must_survive_second_verification(self, authenticate):
        copies = []

        def change(archive, revision):
            copies.append(archive)
            if len(copies) == 2:
                copies[0].write_bytes(b"changed")
            return {(101, 2)}

        authenticate.side_effect = change
        with self.assertRaises(ValueError):
            candidate.check(self.root, self.revision)
        self.assertEqual(len(copies), 2)
        self.assertFalse(any(path.exists() for path in copies))

    def test_checkout_uses_the_actual_root_and_exact_regular_blobs(self):
        from contextlib import chdir

        for algorithm in ("sha1", "sha256"):
            checkout = self.root / algorithm
            checkout.mkdir()
            env = {"PATH": os.environ["PATH"], "HOME": str(self.root), "GIT_CONFIG_NOSYSTEM": "1",
                   "GIT_CONFIG_GLOBAL": os.devnull, "GH_TOKEN": "unused"}
            with self.subTest(algorithm=algorithm), chdir(checkout), patch.dict(os.environ, env, clear=True):
                def git(*args):
                    return subprocess.run(["git", "-c", "user.name=Fixture",
                                           "-c", "user.email=fixture@example.invalid", *args],
                                          check=True, timeout=15, capture_output=True).stdout.strip()

                git("init", "--template=", "-q", "-b", "main", "--object-format=" + algorithm)
                Path("nested").mkdir()
                Path(".gitattributes").write_bytes(b"README.md text eol=lf\n")
                for name in ("Cargo.lock", "LICENSE", "README.md", "nested/README.md"):
                    Path(name).write_bytes(b"fixture\n")
                git("add", ".")
                git("commit", "-qm", "reviewed")
                revision = git("rev-parse", "HEAD").decode()
                with patch("verify_candidates.subprocess.run", wraps=subprocess.run) as run:
                    candidate.reviewed_checkout(revision)
                    for call in run.call_args_list:
                        self.assertNotIn("GH_TOKEN", call.kwargs["env"])
                with chdir("nested"), self.assertRaises(ValueError):
                    candidate.reviewed_checkout(revision)
                with chdir(self.root), patch.dict(os.environ, {
                        "GIT_DIR": str(checkout / ".git"), "GIT_WORK_TREE": str(checkout)}), \
                        self.assertRaises((ValueError, subprocess.CalledProcessError)):
                    candidate.reviewed_checkout(revision)
                for flag in ("assume-unchanged", "skip-worktree"):
                    git("update-index", "--" + flag, "LICENSE")
                    Path("LICENSE").write_bytes(b"changed")
                    self.assertFalse(git("status", "--porcelain"))
                    with self.assertRaises(ValueError):
                        candidate.reviewed_checkout(revision)
                    Path("LICENSE").write_bytes(b"fixture\n")
                    git("update-index", "--no-" + flag, "LICENSE")
                Path("README.md").write_bytes(b"fixture\r\n")
                git("add", "README.md")
                self.assertFalse(git("status", "--porcelain"))
                with self.assertRaises(ValueError):
                    candidate.reviewed_checkout(revision)
                Path("README.md").unlink()
                Path("README.md").symlink_to("nested/README.md")
                git("add", "README.md")
                git("commit", "-qm", "tracked link")
                with self.assertRaises((OSError, ValueError)):
                    candidate.reviewed_checkout(git("rev-parse", "HEAD").decode())

    @patch("verify_candidates.authenticate", return_value={(101, 2)})
    def test_clean_checkout_required_before_authentication(self, authenticate):
        import contextlib
        import io
        import json
        import os
        import sys

        checkout = self.root / "source"
        checkout.mkdir()
        for name in ["Cargo.lock", "LICENSE", "README.md"]:
            (checkout / name).write_bytes(Path(name).read_bytes())
        env = {"PATH": os.environ["PATH"], "HOME": str(self.root), "GIT_CONFIG_NOSYSTEM": "1",
               "GIT_CONFIG_GLOBAL": os.devnull, "GIT_TERMINAL_PROMPT": "0"}
        with contextlib.chdir(checkout), patch.dict(os.environ, env, clear=True):
            def git(*args):
                return subprocess.run(["git", *args], capture_output=True, timeout=15,
                                      check=True).stdout.decode().strip()

            git("init", "--template=", "-q", "-b", "main")
            git("add", ".")
            git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
                "commit", "-qm", "Stage reviewed release metadata")
            head = git("rev-parse", "HEAD")

            def verify(revision, ok, calls=0):
                authenticate.reset_mock()
                out, err = io.StringIO(), io.StringIO()
                with patch.object(sys, "argv", ["verify", str(self.root), revision]), \
                        contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                    if ok:
                        candidate.main()
                    else:
                        with self.assertRaises(SystemExit) as stopped:
                            candidate.main()
                        self.assertEqual(stopped.exception.code, 1)
                if ok:
                    self.assertEqual(authenticate.call_count, 2)
                    self.assertEqual(json.loads(out.getvalue())["revision"], head)
                    self.assertEqual(err.getvalue(), "")
                else:
                    self.assertEqual(authenticate.call_count, calls)
                    self.assertEqual(out.getvalue(), "")
                    self.assertEqual(err.getvalue(), "Signed candidate verification failed\n")

            verify(head, True)
            # Both signatures can succeed while the checkout drifts.
            def drift(*args):
                Path("private-marker").write_text("sensitive fixture")
                return {(101, 2)}

            authenticate.side_effect = drift
            verify(head, False, calls=2)
            authenticate.side_effect = None
            Path("private-marker").unlink()
            verify("0" * 40, False)
            Path("private-marker").write_text("sensitive fixture")
            verify(head, False)
            Path("private-marker").unlink()
            Path("LICENSE").write_text("modified")
            verify(head, False)
            git("add", "LICENSE")
            verify(head, False)
