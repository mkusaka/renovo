"""Opt-in Linux activation rehearsal. Supply two trusted local Renovo builds.

No release or signature evidence is generated. This test executes the selected
binaries as the current user in a private network namespace. Only use
locally reviewed executables and sources.
"""
import argparse
from contextlib import ExitStack
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import stat
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest.mock import patch


ROOT = Path(__file__).resolve().parents[1]
BASE_CASES = ("ecosystems", "groups", "identity", "monorepos", "presets",
              "slug-manager", "slug", "sources", "templates")
PUBLIC_CASES = tuple(f"public-{i:02}" for i in range(16))
PUBLIC_REPLAY_STEP = "Compare pinned Renovate and replay public snapshots"
# Mounted only at the diagnostic path inside a disposable mount namespace.
# Do not run the shell payload. Only its caller and report parser are tested.
SIMULATOR = b'''#!/usr/bin/python3 -I
import os, sys
assert set(os.environ) <= {"HOME", "XDG_RUNTIME_DIR", "PATH", "LC_CTYPE"}
args = sys.argv[1:]
if args == ["info", "--format", "json"]:
    print('{"host":{"security":{"rootless":true},"cgroupVersion":"v2"}}')
elif args[0] == "run":
    expected = {"--no-hosts", "--network=none", "--pull=never", "--read-only",
                "--user=65534:65534", "--cap-drop=all", "--cgroupns=private",
                "--security-opt=no-new-privileges", "--cpus=1", "--pids-limit=64",
                "--entrypoint=/bin/sh", "--timeout=30", "--rm"}
    assert expected.issubset(args)
    assert args[-2] == "-c" and "/proc/self/uid_map" in args[-1]
    assert "--memory=128m" in args or "--memory=96m" in args
    profile = args[-3]
    assert profile in {"sha256:" + digit * 64 for digit in "123"}
    with open("/tmp/observations", "a") as records:
        print(profile[-1], file=records)
    print("134217728")
    print("64")
    print("100000 100000")
    print("UID_MAP")
    print("0", os.getuid(), 1)
    print("1 100000 65536")
elif args[0] != "rm":
    raise ValueError
'''


def digest(data):
    return hashlib.sha256(data).hexdigest()


def public_inputs(directory, stack):
    """Pin exactly the expected files before passing them to Bubblewrap."""
    expected = {f"{case}.{role}.json" for case in PUBLIC_CASES for role in ("snapshot", "reference")}
    base = os.open(directory, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    stack.callback(os.close, base)
    remaining = expected.copy()
    with os.scandir(base) as entries:
        for entry in entries:
            if entry.name not in remaining or not entry.is_file(follow_symlinks=False):
                raise ValueError("unexpected public shadow entry")
            remaining.remove(entry.name)
    if remaining:
        raise ValueError("missing public shadow entry")
    inputs = {}
    for name in sorted(expected):
        fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=base)
        stack.callback(os.close, fd)
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1 or not 0 < info.st_size <= 16 << 20:
            raise ValueError("invalid public shadow file")
        inputs[name] = fd
    return inputs


def stage_public_corpus(mounted, destination):
    from rollout_shadow import PUBLIC_SHADOW_LIMITS, PUBLIC_SHADOW_PIN, corpus, inspect

    # Freeze and verify the same bytes that will enter the mixed rehearsal.
    destination.mkdir(mode=0o700)
    for name, (snapshot, reference) in zip(PUBLIC_CASES, corpus(mounted), strict=True):
        (destination / f"{name}.snapshot.json").write_bytes(snapshot)
        (destination / f"{name}.reference.json").write_bytes(reference)
    expected = {"cases": len(PUBLIC_CASES), "sha256": PUBLIC_SHADOW_PIN}
    if inspect(destination, *PUBLIC_SHADOW_LIMITS) != expected:
        raise ValueError("unexpected public shadow commitment")


def rehearsal_steps(required, *, skip_public_replay=False):
    if skip_public_replay and PUBLIC_REPLAY_STEP not in required:
        raise AssertionError("public replay step missing from required checks")
    return [
        dict(name=name, number=index, status="completed",
             conclusion="skipped" if skip_public_replay and name == PUBLIC_REPLAY_STEP else "success")
        for index, name in enumerate(required, 1)
    ]


def exercise(public=False):
    """Private child entry with synthetic activation state."""
    sys.path.insert(0, "/source/scripts")
    from activate import activate, approved_policy, current
    from package import assemble
    import rollout_shadow
    import release_checks
    import verify_promotion
    from verify_preview import MACHINES, require, verify

    require(Path("/usr/bin/podman").read_bytes() == SIMULATOR)
    revision = "1" * 40

    fixture_pairs = {}
    fixture_receipts = {}

    def fixture(base, candidate):
        base.mkdir()
        hashes = {}
        receipts = {}
        for arch, machine in MACHINES.items():
            native = arch == platform.machine()
            binary = (candidate.read_bytes() if native else
                      b"\x7fELF\x02\x01\x01" + bytes(9) + b"\x03\x00" + machine.to_bytes(2, "little"))
            directory = base / ("renovo-linux-" + arch)
            directory.mkdir()
            archive = assemble(binary, Path("Cargo.lock").read_text(),
                               Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
            hashes[arch] = digest(archive)
            (directory / "renovo.tar.gz").write_bytes(archive)
            (directory / "SHA256SUMS").write_text(digest(archive) + "  renovo.tar.gz\n")
            # Keep native-build records outside the two archive directories.
            receipt = verify(archive, (directory / "SHA256SUMS").read_bytes(), binary, (), arch)
            receipts[arch] = base.with_name(f"{base.name}-{arch}.json")
            receipts[arch].write_text(json.dumps(receipt))
            if native:
                selected = (base, digest(archive), digest(binary))
        fixture_receipts[base] = [receipts[arch] for arch in ("x86_64", "aarch64")]
        fixture_pairs[base] = {"revision": revision, "sha256": hashes, "signing_run": {"id": 101, "attempt": 2}}
        return selected

    def policy(limit):
        managers = {name: {"image": "sha256:" + digit * 64, "memory_mib": limit,
                           "timeout_secs": 30}
                    for name, digit in zip(("bundler", "cargo", "npm"), "123")}
        data = json.dumps({"schema": 1, "service_uid": os.getuid(), "runtime": {
            "schema": 1, "workers": 2, "capacity_mib": 256, "managers": managers}}).encode()
        return approved_policy(io.BytesIO(data), digest(data))

    # Pass synthetic read-only observations through the actual decision code.
    def remote(endpoint):
        if endpoint == "/git/ref/heads/main":
            tip = "2" * 40 if label == "main moved" else revision
            return {"ref": "refs/heads/main", "object": {"type": "commit", "sha": tip}}
        for run, (workflow, names) in enumerate(release_checks.REQUIRED.items(), 1):
            attempt = 2 if label == "upgrade" and workflow == "reference.yml" else 1
            if endpoint == f"/actions/runs/{run}/jobs?filter=latest&per_page=100":
                jobs = [{"run_id": run, "run_attempt": attempt if index == 0 else 1,
                         "head_sha": revision, "id": run * 100 + index, "name": name,
                         "steps": rehearsal_steps(release_checks.REQUIRED_STEPS[name],
                                                  skip_public_replay=(label == "public replay skipped"
                                                                      and name == "compare")),
                         "status": "completed", "conclusion": "success"}
                        for index, name in enumerate(names)]
                return {"total_count": len(jobs), "jobs": jobs}
            if endpoint == (f"/actions/workflows/{workflow}/runs?branch=main&event=push"
                            f"&head_sha={revision}&per_page=100"):
                return {"total_count": 1, "workflow_runs": [{
                    "id": run, "head_sha": revision, "head_branch": "main",
                    "repository": {"full_name": release_checks.REPO, "id": release_checks.REPO_ID},
                    "head_repository": {"full_name": release_checks.REPO, "id": release_checks.REPO_ID},
                    "workflow_id": release_checks.WORKFLOW_IDS[workflow], "event": "push",
                    "path": ".github/workflows/" + workflow, "run_number": 1, "run_attempt": attempt,
                    "status": "completed", "conclusion": "success"}]}
        raise AssertionError("unexpected query")

    gate = release_checks.check

    def review_after_shadow(rev):
        if audit.call_count != count:
            raise AssertionError("release checks started before all shadow comparisons")
        return gate(rev, remote)

    with TemporaryDirectory() as directory, patch("activate.reviewed_checkout",
            side_effect=lambda value: require(value == revision)) as checkout, \
            patch("rollout_shadow.audit", wraps=rollout_shadow.audit) as audit, \
            patch("release_checks.check", side_effect=review_after_shadow) as review, \
            patch("verify_candidates.authenticate", return_value={(101, 2)}) as authenticate:
        root = Path(directory)
        install = root / "install"
        install.mkdir(mode=0o700)
        a = fixture(root / "a", Path("/candidate-a"))
        b = fixture(root / "b", Path("/candidate-b"))
        require(a[-1] != b[-1])
        previous = "empty"
        records = Path("/tmp/observations")
        base_corpus = Path("/source/fixtures/oracle")
        corpus = base_corpus
        if public:
            corpus = root / "corpus"
            stage_public_corpus(Path("/public-shadow"), corpus)
            for case in BASE_CASES:
                for role in ("snapshot", "reference"):
                    filename = f"{case}.{role}.json"
                    (corpus / filename).write_bytes((base_corpus / filename).read_bytes())
        # Generous rehearsal bounds cover local debug builds and shared
        # runners. The one KiB bound deliberately rejects every native build.
        limits = (corpus, 524288, 10000)
        reviewed = rollout_shadow.inspect(*limits)
        count = len(BASE_CASES) + (len(PUBLIC_CASES) if public else 0)
        require(reviewed["cases"] == count)
        approved = (*limits, reviewed["sha256"])
        wrong = (*limits, "0" * 64)
        tight = (corpus, 1, 10000)
        over_budget = (*tight, rollout_shadow.inspect(*tight)["sha256"])
        scenarios = [
            ("initial", a, 128, approved, count),
            ("resource denial", b, 96, approved, 0),
            ("shadow pin denial", b, 128, wrong, 0),
            ("shadow RSS denial", b, 128, over_budget, 1),
            ("main moved", b, 128, approved, count),
            ("public replay skipped", b, 128, approved, count),
            ("upgrade", b, 128, approved, count),
            ("rollback", a, 128, approved, count),
            ("idempotence", a, 128, approved, count),
        ]
        late_denials = {"main moved", "public replay skipped"}
        for label, (archives, pin, expected), limit, shadow, audits in scenarios:
            records.write_bytes(b"")
            audit.reset_mock()
            review.reset_mock()
            promote = label not in ("rollback", "idempotence")
            pair = fixture_pairs[archives]
            approval = digest((json.dumps(pair, sort_keys=True) + "\n").encode())
            try:
                result = activate(archives, revision, install, previous, pin, approved_pair=approval if promote else None,
                                  policy=policy(limit), shadow=shadow, promote_main=promote)
            except ValueError:
                require((audits < count or label in late_denials) and current(install) == previous)
                require(not list(install.glob("pending-*")))
            else:
                require(label not in late_denials and audits == count and current(install) == expected)
                if promote:
                    # Audit the emitted bytes before consuming the individual fields.
                    # Re-read the current checks through an independent observation.
                    raw = json.dumps(result).encode()
                    pins = dict(revision=revision, directory=install, previous=previous,
                                pair=approval, receipts=fixture_receipts[archives],
                                policy=digest(policy(limit)[0]), corpus=corpus, shadow=shadow[3])
                    with patch("verify_promotion.check", side_effect=lambda rev: gate(rev, remote)):
                        receipt = verify_promotion.audit(raw, **pins)
                        require(receipt == dict(schema=1, revision=revision, arch=platform.machine(),
                                                binary_sha256=expected, cases=count))
                        other = b if label == "initial" else a
                        try:
                            verify_promotion.audit(raw, **{**pins, "receipts": fixture_receipts[other[0]]})
                        except ValueError:
                            require(current(install) == expected)
                        else:
                            raise AssertionError("substituted build receipts accepted")
                    measured = result.pop("shadow")
                    require(measured["cases"] == count and measured["sha256"] == shadow[3])
                    require(0 < measured["peak_rss_kib"] <= shadow[1])
                    require(0 <= measured["slowest_median_ms"] <= shadow[2])
                    checks = result.pop("checks")
                    require(checks == gate(revision, remote))
                    if label == "upgrade":
                        require(set(checks["job_attempts"]["reference.yml"].values()) == {1, 2})
                    require(result.pop("signed_pair") == pair)
                    require(result.pop("evidence") == {
                        "schema": 1, "arch": platform.machine(), "archive_sha256": pin,
                        "policy_sha256": digest(policy(limit)[0]), "shadow_sha256": shadow[3],
                        "max_rss_kib": shadow[1], "max_median_ms": shadow[2],
                    })
                require(result == {"previous": previous, "current": expected})
                previous = expected
            require(review.call_count == int(promote and audits == count))
            require(audit.call_count == audits)
            require(records.read_text().splitlines() == (["1"] if limit == 96 else ["1", "2", "3"]))
            print("PASS simulated " + label)
        require(checkout.call_count == authenticate.call_count == 2 * len(scenarios))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("first", type=Path)
    parser.add_argument("second", type=Path)
    parser.add_argument("--public-shadow", type=Path, metavar="DIRECTORY",
                        help="Add exactly 16 public-00 through public-15 snapshot/reference pairs")
    args = parser.parse_args()
    if os.getuid() == 0 or platform.system() != "Linux" or platform.machine() not in ("x86_64", "aarch64"):
        parser.error("run as an unprivileged Linux x86_64 or aarch64 user")
    with TemporaryDirectory() as work, ExitStack() as stack:
        simulator = Path(work) / "runtime"
        simulator.write_bytes(SIMULATOR)
        simulator.chmod(0o500)
        command = ["/usr/bin/bwrap", "--die-with-parent", "--unshare-pid", "--unshare-net", "--clearenv",
                   "--setenv", "HOME", "/tmp", "--setenv", "PATH", "/usr/bin:/bin",
                   "--dir", "/usr/bin", "--ro-bind", "/usr/bin/python3", "/usr/bin/python3",
                   "--ro-bind", "/usr/lib", "/usr/lib", "--symlink", "usr/lib", "/lib",
                   "--dev", "/dev", "--proc", "/proc", "--tmpfs", "/tmp",
                   "--ro-bind", simulator, "/usr/bin/podman"]
        if Path("/usr/lib64").is_dir():
            command.extend(["--ro-bind", "/usr/lib64", "/usr/lib64", "--symlink", "usr/lib64", "/lib64"])
        for path, role in ((args.first, "/candidate-a"), (args.second, "/candidate-b")):
            if not path.is_file() or not 0 < path.stat().st_size <= 64 << 20:
                parser.error("each build must be a regular executable of at most 64 MiB")
            command.extend(["--ro-bind", path.resolve(), role])
        for name in ("Cargo.lock", "README.md", "LICENSE", "scripts/activate.py",
                     "scripts/verify_promotion.py", "scripts/verify_candidates.py", "scripts/verify_preview.py", "scripts/abi.py",
                     "scripts/package.py", "scripts/rehearse_activation.py", "scripts/release_checks.py",
                     "scripts/rollout_shadow.py", "scripts/shadow.py", "scripts/compare.py",
                     "scripts/benchmark.py", "scripts/upstream.py"):
            command.extend(["--ro-bind", ROOT / name, "/source/" + name])
        for case in BASE_CASES:
            for role in ("snapshot", "reference"):
                name = f"fixtures/oracle/{case}.{role}.json"
                command.extend(["--ro-bind", ROOT / name, "/source/" + name])
        inputs = {} if args.public_shadow is None else public_inputs(args.public_shadow, stack)
        if inputs:
            command.extend(["--dir", "/public-shadow"])
        for name, fd in inputs.items():
            command.extend(["--ro-bind-fd", str(fd), "/public-shadow/" + name])
        command.extend(["--chdir", "/source", "/usr/bin/python3", "-I", "-B", "-c",
                        "import runpy, sys; runpy.run_path('scripts/rehearse_activation.py')"
                        "['exercise'](sys.argv[1] == 'public')", "public" if inputs else "base"])
        result = subprocess.run(command, stdin=subprocess.DEVNULL, env={}, timeout=300, check=True,
                                capture_output=True, pass_fds=tuple(inputs.values()))
        sys.stdout.buffer.write(result.stdout)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError):
        raise SystemExit("Simulated activation failed. Check the builds and namespace prerequisites.") from None
