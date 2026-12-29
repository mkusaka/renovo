"""Mount a trusted local rehearsal and synthetic tools in a Linux namespace.

The network namespace is shared with the host. Use only independently reviewed
builds and synthetic fixtures. The helper never installs a host command.
"""
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory


def run(binary: Path, source: Path, tools: tuple[str, ...], child_args: list[str]) -> None:
    if sys.platform != "linux" or os.getuid() == 0:
        raise ValueError("run as an unprivileged Linux user")
    if not tools or len(set(tools)) != len(tools) or not set(tools) <= {"curl", "podman"}:
        raise ValueError("invalid rehearsal tools")
    binary = binary.resolve(strict=True)
    if not binary.is_file() or not 0 < binary.stat().st_size <= 64 << 20:
        raise ValueError("invalid rehearsal build")
    with TemporaryDirectory() as work:
        # Use one immutable copy for both the driver and every mock command.
        mock = Path(work) / "exercise.py"
        mock.write_bytes(source.read_bytes())
        mock.chmod(0o500)
        cmd = ["/usr/bin/bwrap", "--die-with-parent", "--unshare-pid", "--clearenv",
               "--dir", "/usr/bin", "--ro-bind", "/usr/bin/python3", "/usr/bin/python3",
               "--ro-bind", "/usr/bin/git", "/usr/bin/git", "--ro-bind", "/usr/lib", "/usr/lib",
               "--symlink", "usr/lib", "/lib", "--dev", "/dev", "--proc", "/proc",
               "--tmpfs", "/tmp", "--ro-bind", binary, "/renovo",
               "--ro-bind", mock, "/exercise.py"]
        for tool in tools:
            cmd.extend(["--ro-bind", mock, "/usr/bin/" + tool])
        if Path("/usr/lib64").is_dir():
            cmd.extend(["--ro-bind", "/usr/lib64", "/usr/lib64", "--symlink", "usr/lib64", "/lib64"])
        cmd.extend(["/usr/bin/python3", "-I", "-B", "/exercise.py", "--child", *child_args])
        result = subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True, env={},
                                timeout=90, check=True)
        sys.stdout.buffer.write(result.stdout)
