"""Exercise a private Linux switch with CI builds and preloaded rootless images.

Run only on a trusted main push after local package verification. This checks
the switch layer with same-run builds. It does not approve a signed release,
modify a service installation or use deployment or registry credentials.
"""
from hashlib import sha256
import io
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory

import activate
import rollout_shadow
from verify_preview import build_prefixes, require, verify


# Linux child high-water marks can include the Python switcher's resident
# debug and release builds at spawn. Keep the separate 64 MiB CI gate intact.
SHADOW = (Path("fixtures/oracle"), 131072, 2000,
          "8e0d70f582467cf1b88d2c6f007f0c5bef5225b84b8a611d5d6a3003e1fb8aa7")
LIMIT = 64 << 20


def trusted_checkout():
    require(sys.platform == "linux" and os.environ["GITHUB_ACTIONS"] == "true"
            and os.environ["GITHUB_REPOSITORY"] == "mkusaka/renovo"
            and os.environ["GITHUB_EVENT_NAME"] == "push"
            and os.environ["GITHUB_REF"] == "refs/heads/main")
    revision = os.environ["GITHUB_SHA"]
    require(re.fullmatch("(?:[0-9a-f]{40}|[0-9a-f]{64})", revision) and revision.strip("0"))

    def git(*args):
        return subprocess.run(["git", *args], check=True, capture_output=True,
                              stdin=subprocess.DEVNULL, timeout=15).stdout.strip()

    require(git("rev-parse", "HEAD") == revision.encode())
    git("diff", "--quiet", "HEAD", "--", "Cargo.toml", "Cargo.lock", "LICENSE",
        "README.md", "scripts", "src", "fixtures/oracle", "fixtures/mixed.json")


def read(path, limit=LIMIT):
    require(not path.is_symlink() and path.is_file() and 0 < path.stat().st_size <= limit)
    return path.read_bytes()


def local_build():
    dist = Path("target/dist")
    binary = read(dist / "renovo")
    require(binary == read(Path("target/release/renovo")))
    verify(read(dist / "renovo.tar.gz"), read(dist / "SHA256SUMS", 256),
           binary, build_prefixes(), platform.machine())
    return binary


def policy(capacity, *, wrong_image=False):
    managers = {}
    for name in ("bundler", "cargo", "npm"):
        image = os.environ[f"RENOVO_{name.upper()}_IMAGE"]
        require(re.fullmatch("sha256:[0-9a-f]{64}", image))
        managers[name] = dict(image=image, memory_mib=128, timeout_secs=30)
    require(len({value["image"] for value in managers.values()}) == 3)
    if wrong_image:
        # Use a valid local image, valid limits and a known manager. The
        # pinned Node image does not provide Cargo. Only the tool check
        # should reject this profile.
        managers = {"cargo": managers["npm"]}
    runtime = dict(schema=1, workers=3, capacity_mib=capacity, managers=managers)
    data = json.dumps(dict(schema=1, service_uid=activate.service_uid(), runtime=runtime),
                      sort_keys=True).encode()
    return activate.approved_policy(io.BytesIO(data), sha256(data).hexdigest())


def across_switch(root, previous, target, move):
    """Keep a real reader open across the pointer change in the disposable installation."""
    source = Path("fixtures/mixed.json").read_bytes()
    with subprocess.Popen([root / "current", "plan"], cwd="/", env={}, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
        try:
            # Popen has executed the native binary. EOF is deliberately withheld.
            executable = Path("/proc") / str(child.pid) / "exe"
            require(executable.samefile(root / previous))
            child.stdin.write(source[:1])
            child.stdin.flush()
            move()
            require(executable.samefile(root / previous) and not executable.samefile(root / "current"))
            require((root / "current").samefile(root / target))
            out, err = child.communicate(source[1:], timeout=15)
            require(child.returncode == 0 and not err)
        finally:
            if child.poll() is None:
                child.kill()
                child.wait()
    fresh = subprocess.run([root / "current", "plan"], cwd="/", env={}, input=source,
                           capture_output=True, check=True, timeout=15)
    require(not fresh.stderr and fresh.stdout == out)
    plan = json.loads(out)
    require(plan["dependencies"] == 2 and len(plan["groups"]) == 1 and not plan["warnings"])
    require(sorted(job["manager"] for job in plan["groups"][0]["jobs"]) == ["bundler", "npm"])


def exercise(root, previous, candidate):
    before, after = (sha256(data).hexdigest() for data in (previous, candidate))
    require(before != after and activate.current(root) == "empty")
    require(rollout_shadow.inspect(*SHADOW[:3]) == {"cases": 9, "sha256": SHADOW[3]})
    approved = policy(256)

    def move(expected, data, target):
        result = activate.switch(root, expected, data, policy=approved, shadow=SHADOW)
        require(result == {"previous": expected, "current": target})
        require(activate.current(root) == target and not list(root.glob("pending-*")))

    move("empty", previous, before)

    def reject(profile):
        try:
            # A shadow comparison failure must not count as a policy denial.
            activate.switch(root, before, candidate, policy=profile)
        except ValueError:
            # The switch hides diagnostics from a rejected process.
            pass
        else:
            raise ValueError("unexpected policy acceptance")
        activate.installed(root / after)
        require(activate.current(root) == before and not list(root.glob("pending-*")))

    # A 128 MiB job cannot fit in this deliberately undersized budget.
    denied = policy(64)
    reject(denied)
    # This check fails before any launch, even with an empty environment.
    check = subprocess.run([str((root / after).resolve()), "sandbox-check", "--policy"],
                           input=denied[0], env={}, cwd="/", capture_output=True, timeout=15)
    require(check.returncode == 1 and not check.stdout
            and check.stderr == b"renovo: sandbox policy check failed\n")
    reject(policy(256, wrong_image=True))
    across_switch(root, before, after, lambda: move(before, candidate, after))
    move(after, candidate, after)
    across_switch(root, after, before, lambda: move(after, previous, before))
    return dict(profiles=3, shadow_cases=9, live_readers=2, initial=True, denied=True, upgrade=True,
                wrong_image_denied=True, replay=True, rollback=True)


def private_switch(root, candidate):
    """Use both installed binaries under a separate, synthetic registry supervisor."""
    before = activate.current(root)
    after = sha256(candidate).hexdigest()
    require(before != "empty" and before != after)
    activate.installed(root / after)
    env = {"PATH": "/usr/bin:/bin", "RENOVO_REHEARSAL": "podman"}
    for key in ("HOME", "XDG_RUNTIME_DIR"):
        if key in os.environ:
            env[key] = os.environ[key]
    command = [sys.executable, "-IB", "scripts/rehearse_private.py",
               "--binary", root / after, "--previous", root / before]
    result = subprocess.run(command, env=env, capture_output=True, check=True,
                            stdin=subprocess.DEVNULL, timeout=105)
    require(not result.stderr and 0 < len(result.stdout) <= 1024)
    report = activate.decode_record(result.stdout)
    expected = dict(simulated=True, workers=2, denied=4, accepted=1, inspection=dict(
        scopes_checked=2, stale_denials=1, replay_denials=1, dispatch_denials=1,
        invalid_input_denials=8, busy_ledger_denials=2, switch=dict(selections=3, replay_denials=3)))
    require(json.dumps(report, sort_keys=True) == json.dumps(expected, sort_keys=True))
    require(activate.current(root) == before)
    activate.installed(root / after)
    return expected["inspection"]["switch"]


def main():
    trusted_checkout()
    candidate = local_build()
    with TemporaryDirectory() as work:
        private = Path(work)
        install = private / "install"
        install.mkdir(mode=0o700)
        previous = private / "previous"
        # Only the private copy may be stripped. The debug build and original
        # release package stay intact for subsequent verification.
        subprocess.run(["/usr/bin/strip", "--strip-all", "-o", previous, "target/debug/renovo"],
                       capture_output=True, check=True, stdin=subprocess.DEVNULL, timeout=60)
        report = exercise(install, read(previous), candidate)
        report["private_control_switch"] = private_switch(install, candidate)
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    try:
        main()
    except (OSError, EOFError, ValueError, TypeError, KeyError, tarfile.TarError,
            subprocess.SubprocessError):
        sys.exit("Worker switch rehearsal failed")
