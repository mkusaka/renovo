"""Opt-in Linux activation rehearsal. Supply two trusted local Renovo builds.

No release or signature evidence is generated. This test executes the selected
binaries under the current user. It has no network requests but shares the
host network namespace. Only use locally reviewed executables and sources.
"""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest.mock import patch


ROOT = Path(__file__).resolve().parents[1]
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


def exercise():
    """Private child entry, using only synthetic state under the fixture root."""
    sys.path.insert(0, "/source/scripts")
    from activate import activate, approved_policy, current
    from package import assemble
    from verify_preview import MACHINES, require

    require(Path("/usr/bin/podman").read_bytes() == SIMULATOR)
    revision = "1" * 40

    def fixture(base, candidate):
        base.mkdir()
        for arch, machine in MACHINES.items():
            native = arch == platform.machine()
            binary = (candidate.read_bytes() if native else
                      b"\x7fELF\x02\x01\x01" + bytes(11) + machine.to_bytes(2, "little"))
            directory = base / ("renovo-linux-" + arch)
            directory.mkdir()
            archive = assemble(binary, Path("Cargo.lock").read_text(),
                               Path("LICENSE").read_bytes(), Path("README.md").read_bytes())
            (directory / "renovo.tar.gz").write_bytes(archive)
            (directory / "SHA256SUMS").write_text(digest(archive) + "  renovo.tar.gz\n")
            if native:
                selected = (base, digest(archive), digest(binary))
        return selected

    def git(args, **options):
        require(args[0] == "git" and args[1] in ("rev-parse", "status"))
        data = revision.encode() if args[1] == "rev-parse" else b""
        return subprocess.CompletedProcess(args, 0, stdout=data)

    def policy(limit):
        managers = {name: {"image": "sha256:" + digit * 64, "memory_mib": limit,
                           "timeout_secs": 30}
                    for name, digit in zip(("bundler", "cargo", "npm"), "123")}
        data = json.dumps({"schema": 1, "service_uid": os.getuid(), "runtime": {
            "schema": 1, "workers": 2, "capacity_mib": 256, "managers": managers}}).encode()
        return approved_policy(io.BytesIO(data), digest(data))

    with TemporaryDirectory() as directory, patch("activate.subprocess.run", side_effect=git), \
            patch("verify_candidates.authenticate") as authenticate:
        root = Path(directory)
        install = root / "install"
        install.mkdir(mode=0o700)
        a = fixture(root / "a", Path("/candidate-a"))
        b = fixture(root / "b", Path("/candidate-b"))
        require(a[-1] != b[-1])
        previous = "empty"
        records = Path("/tmp/observations")
        for label, (archives, pin, expected), limit in [
            ("initial", a, 128), ("resource denial", b, 96), ("upgrade", b, 128),
            ("rollback", a, 128), ("idempotence", a, 128),
        ]:
            records.write_bytes(b"")
            try:
                result = activate(archives, revision, install, previous, pin, policy=policy(limit))
            except ValueError:
                require(limit == 96 and current(install) == previous)
                require(records.read_text().splitlines() == ["1"])
            else:
                require(limit == 128 and current(install) == expected)
                require(result == {"previous": previous, "current": expected})
                require(records.read_text().splitlines() == ["1", "2", "3"])
                previous = expected
            print("PASS simulated " + label)
        require(authenticate.call_count == 10)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("first", type=Path)
    parser.add_argument("second", type=Path)
    args = parser.parse_args()
    if os.getuid() == 0 or platform.system() != "Linux" or platform.machine() not in ("x86_64", "aarch64"):
        parser.error("run as an unprivileged Linux x86_64 or aarch64 user")
    with TemporaryDirectory() as work:
        simulator = Path(work) / "runtime"
        simulator.write_bytes(SIMULATOR)
        simulator.chmod(0o500)
        command = ["/usr/bin/bwrap", "--die-with-parent", "--unshare-pid", "--clearenv",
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
                     "scripts/verify_candidates.py", "scripts/verify_preview.py",
                     "scripts/package.py", "scripts/rehearse_activation.py"):
            command.extend(["--ro-bind", ROOT / name, "/source/" + name])
        command.extend(["--chdir", "/source", "/usr/bin/python3", "-I", "-B", "-c",
                        "import runpy; runpy.run_path('scripts/rehearse_activation.py')['exercise']()"])
        result = subprocess.run(command, stdin=subprocess.DEVNULL, env={}, timeout=300, check=True,
                                capture_output=True)
        sys.stdout.buffer.write(result.stdout)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError):
        raise SystemExit("Simulated activation failed. Check the builds and namespace prerequisites.") from None
