"""Mount a trusted local rehearsal and synthetic tools in a Linux namespace.

The default Bubblewrap backend requires a private network namespace.
The CI Podman backend requests a private network with no egress. Use only independently reviewed
builds and synthetic fixtures. The helper never installs a host command.
"""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory


def podman(root, binary, mock, tools, previous=None):
    # A standalone root filesystem, with no image pull, repository mount
    # or inherited runtime environment. Only trusted local files enter it.
    root.mkdir(mode=0o755)
    for name in ("usr", "usr/bin", "usr/lib", "tmp", "etc", "dev", "proc", "sys"):
        (root / name).mkdir(mode=0o755)
    (root / "lib").symlink_to("usr/lib")
    libs = ["--volume=/usr/lib:/usr/lib:ro"]
    if Path("/usr/lib64").is_dir():
        (root / "usr/lib64").mkdir(mode=0o755)
        (root / "lib64").symlink_to("usr/lib64")
        libs.append("--volume=/usr/lib64:/usr/lib64:ro")
    files = [(binary, "renovo"), (mock, "exercise.py"),
             ("/usr/bin/git", "usr/bin/git"), ("/usr/bin/python3", "usr/bin/python3")]
    if previous is not None:
        files.append((previous, "previous"))
    for source, name in files:
        shutil.copyfile(source, root / name)
        (root / name).chmod(0o555)
    for tool in tools:
        os.link(root / "exercise.py", root / "usr/bin" / tool)
    # Directory permissions must be traversable by the unprivileged
    # container user even if the invoking operator uses umask 077. The
    # parent TemporaryDirectory remains 0700 and is never mounted.
    for directory, _, _ in os.walk(root):
        os.chmod(directory, 0o755)
    return ["/usr/bin/podman", "run", "--rm", "--network=none", "--http-proxy=false",
            "--no-hosts", "--read-only", "--read-only-tmpfs=false", "--cap-drop=all",
            "--security-opt=no-new-privileges", "--user=65534:65534", "--workdir=/",
            "--pids-limit=64", "--memory=512m", "--timeout=80", "--log-driver=none",
            "--tmpfs=/tmp:rw,nosuid,nodev,noexec,size=64m,mode=1777", *libs, "--rootfs", root]


def build(path):
    path = path.resolve(strict=True)
    if not path.is_file() or not 0 < path.stat().st_size <= 64 << 20:
        raise ValueError("invalid rehearsal build")
    return path


def fingerprint(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").digest()


def run(binary: Path, source: Path, tools: tuple[str, ...], child_args: list[str], *, previous=None) -> bytes:
    if sys.platform != "linux" or os.getuid() == 0:
        raise ValueError("run as an unprivileged Linux user")
    if not tools or len(set(tools)) != len(tools) or not set(tools) <= {"curl", "podman"}:
        raise ValueError("invalid rehearsal tools")
    binary = build(binary)
    if previous is not None:
        previous = build(previous)
        if fingerprint(binary) == fingerprint(previous):
            raise ValueError("expected distinct rehearsal builds")
    with TemporaryDirectory() as work:
        # Use one immutable copy for both the driver and every mock command.
        mock = Path(work) / "exercise.py"
        mock.write_bytes(source.read_bytes())
        mock.chmod(0o500)
        cmd = ["/usr/bin/bwrap", "--die-with-parent", "--unshare-pid", "--unshare-net", "--clearenv",
               "--dir", "/usr/bin", "--ro-bind", "/usr/bin/python3", "/usr/bin/python3",
               "--ro-bind", "/usr/bin/git", "/usr/bin/git", "--ro-bind", "/usr/lib", "/usr/lib",
               "--symlink", "usr/lib", "/lib", "--dev", "/dev", "--proc", "/proc",
               "--tmpfs", "/tmp", "--ro-bind", binary, "/renovo",
               "--ro-bind", mock, "/exercise.py"]
        if previous is not None:
            cmd.extend(["--ro-bind", previous, "/previous"])
        for tool in tools:
            cmd.extend(["--ro-bind", mock, "/usr/bin/" + tool])
        if Path("/usr/lib64").is_dir():
            cmd.extend(["--ro-bind", "/usr/lib64", "/usr/lib64", "--symlink", "usr/lib64", "/lib64"])
        env = {}
        backend = os.environ.get("RENOVO_REHEARSAL", "bubblewrap")
        if backend == "podman":
            cmd = podman(Path(work) / "root", binary, mock, tools, previous)
            env = {"PATH": "/usr/bin:/bin"}
            for name in ("HOME", "XDG_RUNTIME_DIR"):
                if name in os.environ:
                    env[name] = os.environ[name]
        elif backend != "bubblewrap":
            raise ValueError("unknown runtime")
        cmd.extend(["/usr/bin/python3", "-I", "-B", "/exercise.py", "--child", *child_args])
        try:
            result = subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, env=env,
                                    timeout=90, check=True)
        except subprocess.CalledProcessError as error:
            if backend == "podman":
                category = {125: "runtime setup", 126: "command permission",
                            127: "missing executable"}.get(error.returncode, "fixture execution")
                if tools == ("curl", "podman"):
                    category = {
                        71: "offline route checks",
                        72: "Docker Hub aliases",
                        73: "worker source validation",
                        74: "paired worker accounting",
                        75: "private approval and dispatch",
                        76: "npm and Bundler registry routes",
                    }.get(error.returncode, category)
                print(f"Rehearsal failed during {category}", file=sys.stderr)
            raise
        # The runtime may return arbitrary text even with status zero.
        # Callers validate a single report and publish a fresh projection.
        if not 0 < len(result.stdout) <= 4096:
            raise ValueError("invalid rehearsal report size")
        return result.stdout
