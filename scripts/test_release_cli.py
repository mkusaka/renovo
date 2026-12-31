"""Exercise release clients with a local Git checkout and a fixture-only gh process."""
import hashlib
import json
import os
import platform
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from package import assemble
from release_checks import REQUIRED_STEPS


SCRIPTS = Path(__file__).resolve().parent
REPO = "mkusaka/renovo"
GH = '''#!/usr/bin/env python3
import hashlib, json, os, sys
from pathlib import Path

root = Path(os.environ["HOME"])
log = root / "calls"
args = sys.argv[1:]
if args[:2] == ["attestation", "verify"]:
    archive = Path(args[2])
    if archive.name != "renovo.tar.gz" or archive.parent.parent != root / "private":
        sys.exit(3)
    args[2] = hashlib.sha256(archive.read_bytes()).hexdigest()
index = len(log.read_text().splitlines())
with log.open("a") as f:
    print(json.dumps(args), file=f)
print(json.dumps(json.loads((root / "responses").read_bytes())[index]))
print("fixture-only diagnostic", file=sys.stderr)
if str(index) == os.environ.get("FAIL_AT"):
    sys.exit(4)
'''


@unittest.skipUnless(os.name == "posix", "POSIX process fixture")
class ReleaseClients(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.checkout = self.root / "checkout"
        self.checkout.mkdir()
        private = self.root / "private"
        private.mkdir()
        # No fallback to a host gh installation, user credentials or global git config.
        tools = self.root / "tools"
        tools.mkdir()
        (tools / "python3").symlink_to(sys.executable)
        (tools / "git").symlink_to(shutil.which("git"))
        (tools / "gh").write_text(GH)
        (tools / "gh").chmod(0o700)
        self.env = dict(PATH=str(tools), HOME=str(self.root), TMPDIR=str(private),
                        GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull,
                        GIT_TERMINAL_PROMPT="0")

    def invoke(self, args, responses, calls, *, error=None, stdin=b"", **env):
        log = self.root / "calls"
        log.write_text("")
        (self.root / "responses").write_text(json.dumps(responses))
        # One invocation starts several isolated Git and fixture gh clients.
        # Allow for process startup under contention without changing the
        # deadlines on individual requests in the release implementation.
        result = subprocess.run([sys.executable, *args], cwd=self.checkout, env=self.env | env,
                                input=stdin, capture_output=True, timeout=90)
        self.assertEqual([json.loads(line) for line in log.read_text().splitlines()], calls)
        self.assertEqual(list((self.root / "private").iterdir()), [])
        if error:
            self.assertEqual((result.returncode, result.stdout, result.stderr),
                             (1, b"", (error + "\n").encode()))
            return None
        self.assertEqual((result.returncode, result.stderr), (0, b""))
        return json.loads(result.stdout)

    def test_main_checks_use_exact_read_queries_and_hold_failed_processes(self):
        sha = "ab" * 32
        args = ["-IB", SCRIPTS / "release_checks.py"]
        self.env.update(GITHUB_REF="refs/heads/main", GITHUB_REPOSITORY=REPO, GITHUB_SHA=sha)
        error = "Main revision or required workflow results could not be confirmed"
        for override in ({"GITHUB_REPOSITORY": "other/renovo"}, {"GITHUB_REF": "refs/heads/topic"}):
            self.invoke(args, [], [], error=error, **override)
        prefix = ["api", "--hostname", "github.com", "--method", "GET"]
        reports = {"ci.yml": 101, "reference.yml": 102}
        calls, responses = [], []
        for name, run_id in reports.items():
            calls.append(prefix + [f"repos/{REPO}/actions/workflows/{name}/runs?"
                                   f"branch=main&event=push&head_sha={sha}&per_page=100"])
            run = dict(id=run_id, run_number=1, run_attempt=1, head_sha=sha, head_branch="main", event="push",
                       path=".github/workflows/" + name, repository=dict(full_name=REPO, id=1516288288),
                       head_repository=dict(full_name=REPO, id=1516288288),
                       workflow_id={"ci.yml": 472677535, "reference.yml": 472745028}[name],
                       status="completed", conclusion="success")
            responses.append(dict(total_count=1, workflow_runs=[run]))
        jobs = {}
        for name, required in [("ci.yml", ["test", "scm-observation"]),
                               ("reference.yml", ["compare", "fuzz", "verify", "coverage"])]:
            number = reports[name]
            calls.append(prefix + [f"repos/{REPO}/actions/runs/{number}/jobs?filter=latest&per_page=100"])
            jobs[name] = {key: number*10+i for i, key in enumerate(required)}
            rows = [dict(name=key, id=uid, run_id=number, run_attempt=1, head_sha=sha, status="completed", conclusion="success",
                         steps=[dict(name=label, number=i, status="completed", conclusion="success")
                                for i, label in enumerate(REQUIRED_STEPS[key], 1)])
                    for key, uid in jobs[name].items()]
            responses.append(dict(total_count=len(rows), jobs=rows))
        calls.extend(calls[:2])
        responses.extend(responses[:2])
        calls.append(prefix + [f"repos/{REPO}/git/ref/heads/main"])
        responses.append(dict(ref="refs/heads/main", object=dict(type="commit", sha=sha)))
        self.assertEqual(self.invoke(args, responses, calls), dict(
            revision=sha, runs=reports, jobs=jobs, run_attempts=dict.fromkeys(reports, 1),
            job_attempts={name: dict.fromkeys(rows, 1) for name, rows in jobs.items()}))
        # A nonzero exit must veto even a syntactically valid, successful JSON response.
        for index in range(len(calls)):
            self.invoke(args, responses, calls[:index+1], error=error, FAIL_AT=str(index))

    def git(self, *args):
        return subprocess.run(["git", *args], cwd=self.checkout, env=self.env, timeout=15,
                              check=True, capture_output=True).stdout.decode().strip()

    def candidate(self, label):
        lock = '[[package]]\nname = "renovo"\nversion = "0.1.0"\n'
        (self.checkout / "Cargo.lock").write_text(lock)
        (self.checkout / "README.md").write_bytes(label)
        (self.checkout / "LICENSE").write_bytes(b"License")
        self.git("add", ".")
        self.git("-c", "user.name=Fixture", "-c", "user.email=test@example.invalid",
                 "commit", "-qm", "Review fixture")
        sha = self.git("rev-parse", "HEAD")
        archives = self.root / sha
        digests, binaries, calls = {}, {}, []
        for arch, machine in (("x86_64", 62), ("aarch64", 183)):
            elf = b"\x7fELF\x02\x01\x01" + bytes(9) + b"\x03\x00" + machine.to_bytes(2, "little")
            elf += label
            binaries[arch] = hashlib.sha256(elf).hexdigest()
            data = assemble(elf, lock, b"License", label)
            digests[arch] = hashlib.sha256(data).hexdigest()
            directory = archives / ("renovo-linux-" + arch)
            directory.mkdir(parents=True)
            (directory / "renovo.tar.gz").write_bytes(data)
            (directory / "SHA256SUMS").write_text(digests[arch] + "  renovo.tar.gz\n")
            calls.append(["attestation", "verify", digests[arch], "--repo", REPO,
                          "--signer-workflow", REPO + "/.github/workflows/candidate.yml",
                          "--source-digest", sha, "--source-ref", "refs/heads/main",
                          "--predicate-type", "https://slsa.dev/provenance/v1",
                          "--deny-self-hosted-runners", "--format", "json"])

        def verified(run, attempt=2):
            uri = f"https://github.com/{REPO}/actions/runs/{run}/attempts/{attempt}"
            workflow = f"https://github.com/{REPO}/.github/workflows/candidate.yml@refs/heads/main"
            cert = dict(buildTrigger="workflow_dispatch", sourceRepositoryIdentifier="1516288288",
                        buildConfigURI=workflow, buildSignerURI=workflow, buildConfigDigest=sha,
                        buildSignerDigest=sha, runInvocationURI=uri)
            return [dict(verificationResult=dict(signature=dict(certificate=cert)))]


        return sha, archives, digests, binaries, calls, verified

    def test_dispatch_cli_rechecks_both_native_receipts_and_hosted_attempt(self):
        from candidate_jobs import DISPATCH
        from package import inventory

        self.git("init", "--template=", "-q", "-b", "main", "--object-format=sha256")
        sha, archives, digests, binaries, verification, verified = self.candidate(b"Dispatch")
        pair = dict(revision=sha, sha256=digests, signing_run=dict(id=101, attempt=2))
        raw = (json.dumps(pair, sort_keys=True) + "\n").encode()
        pin = hashlib.sha256(raw).hexdigest()
        bom = inventory((self.checkout / "Cargo.lock").read_text())
        sbom = hashlib.sha256((json.dumps(bom, indent=2, sort_keys=True) + "\n").encode()).hexdigest()
        receipts = []
        for arch in ("x86_64", "aarch64"):
            path = self.root / (arch + ".json")
            path.write_text(json.dumps(dict(schema=1, arch=arch, archive_sha256=digests[arch],
                                            binary_sha256=binaries[arch], sbom_sha256=sbom)))
            receipts.append(path)
        args = ["-B", SCRIPTS / "review_dispatch.py", archives, sha, "101",
                "--approved-pair", pin, "--build-receipts", *receipts]
        repo = dict(id=1516288288, full_name=REPO)
        run = dict(id=101, run_attempt=3, head_sha=sha, head_branch="main", repository=repo,
                   head_repository=repo, event="workflow_dispatch", workflow_id=472729722,
                   path=".github/workflows/candidate.yml", status="completed", conclusion="success")
        jobs = []
        for index, (name, labels) in enumerate(DISPATCH.items(), 1):
            steps = [dict(number=n, name=label, status="completed", conclusion="success")
                     for n, label in enumerate(labels, 1)]
            jobs.append(dict(id=1000 + index, name=name, head_sha=sha, steps=steps, run_id=101,
                             run_attempt=3 if name.startswith("verify") else 2,
                             status="completed", conclusion="success"))
        probe = [run, dict(total_count=8, jobs=jobs), run]
        prefix = ["api", "--hostname", "github.com", "--method", "GET"]
        endpoint = f"repos/{REPO}/actions/runs/101"
        queries = [prefix + [endpoint + suffix] for suffix in ("", "/jobs?filter=latest&per_page=100", "")]
        calls = queries + verification + queries
        replies = probe + [verified(101), verified(101)] + probe
        report = self.invoke(args, replies, calls, stdin=raw)
        self.assertEqual(report, dict(schema=1, revision=sha, run_id=101, run_attempt=3,
                                      signing_attempt=2, verified_jobs=8, verified_architectures=2))
        failure = "Signed dispatch evidence could not be confirmed"
        replies[-1] = dict(run, run_attempt=4)
        self.invoke(args, replies, calls, stdin=raw, error=failure)
        receipts[1].write_text(json.dumps(dict(json.loads(receipts[1].read_bytes()), sbom_sha256="1"*64)))
        self.invoke(args, [], [], stdin=raw, error=failure)

    def test_both_private_archive_copies_require_successful_attestation_commands(self):
        self.git("init", "--template=", "-q", "-b", "main")
        sha, archives, digests, _, calls, verified = self.candidate(b"Fixture")
        args = ["-B", SCRIPTS / "verify_candidates.py", archives, sha]
        responses = [verified(101), verified(101)]
        expected = dict(revision=sha, sha256=digests, signing_run=dict(id=101, attempt=2))
        report = self.invoke(args, responses, calls)
        self.assertEqual(report, expected)
        # A copied workflow summary can lose its final newline and spacing.
        pin = subprocess.run([sys.executable, "-B", SCRIPTS / "verify_candidates.py", "--review-digest", sha],
                             cwd=self.checkout, env=self.env, capture_output=True, check=True, timeout=15,
                             input=json.dumps(report, separators=(",", ":")).encode())
        self.assertEqual(pin.stderr, b"")
        self.assertEqual(pin.stdout.decode(), hashlib.sha256(
            (json.dumps(expected, sort_keys=True) + "\n").encode()).hexdigest() + "\n")
        self.invoke(args, [verified(101), verified(102)], calls, error="Signed candidate verification failed")
        actions = dict(GITHUB_ACTIONS="true", GITHUB_WORKFLOW_REF=REPO + "/.github/workflows/candidate.yml@refs/heads/main",
                       GITHUB_EVENT_NAME="workflow_dispatch", GITHUB_RUN_ID="101", GITHUB_RUN_ATTEMPT="3")
        self.assertEqual(self.invoke(args, responses, calls, **actions), expected)
        self.invoke(args, [verified(102)] * 2, calls, error="Signed candidate verification failed", **actions)
        for index in range(2):
            self.invoke(args, responses, calls[:index+1], FAIL_AT=str(index),
                        error="Signed candidate verification failed")

    @unittest.skipUnless(sys.platform == "linux" and platform.machine() in ("x86_64", "aarch64"),
                         "Linux activation architecture")
    def test_signed_pair_recovery_across_two_reviewed_revisions(self):
        # Two real Git revisions, two synthetic architecture pairs. No
        # sandbox or shadow options: no bytes from the archives execute.
        self.git("init", "--template=", "-q", "-b", "main", "--object-format=sha256")
        installed = self.root / "deployment"
        installed.mkdir(mode=0o700)
        arch = platform.machine()
        failed = "Activation unconfirmed. Inspect current before retrying."

        def activate(pair, previous, run, *, altered=None):
            sha, archives, digests, binaries, calls, verified = pair
            args = ["-B", SCRIPTS / "activate.py", archives, sha, installed,
                    "--expected-binary", previous, "--approved-archive", digests[arch]]
            if previous != "empty":
                summary = dict(revision=sha, sha256=digests, signing_run=dict(id=run, attempt=2))
                args += ["--approved-pair", hashlib.sha256((json.dumps(summary, sort_keys=True) + "\n").encode()).hexdigest()]
            responses = [verified(run), verified(run)]
            if altered == "attempt":
                responses[1] = verified(run, 1)
            elif altered == "digest":
                cert = responses[1][0]["verificationResult"]["signature"]["certificate"]
                cert["buildSignerDigest"] = "0" * 64
            link = installed / "current"
            before = os.readlink(link) if link.is_symlink() else "empty"
            result = self.invoke(args, responses, calls, error=failed if altered else None)
            if altered:
                selected = before
            else:
                selected = binaries[arch]
                self.assertEqual(result, dict(previous=previous, current=selected))
            self.assertEqual(os.readlink(link), selected)
            self.assertEqual(hashlib.sha256(link.read_bytes()).hexdigest(), selected)
            self.assertFalse(list(installed.glob("pending-*")))
            return selected

        old = self.candidate(b"first")
        first = activate(old, "empty", 101)
        new = self.candidate(b"second")
        second = activate(new, first, 102)
        self.assertNotEqual(second, first)
        self.git("checkout", "--detach", "-q", old[0])
        for fault in ("attempt", "digest"):
            self.assertEqual(activate(old, second, 101, altered=fault), second)
        self.assertEqual(activate(old, second, 101), first)
        # A lost acknowledgement leaves a stale expected digest. The
        # operator has to observe the selected binary before retrying.
        self.assertEqual(activate(old, second, 101, altered="stale"), first)
        self.assertEqual(activate(old, first, 101), first)
