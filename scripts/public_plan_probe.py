"""Launch the public plan rehearsal without runner descriptors or credentials."""
from pathlib import Path
import subprocess
import sys


def probe(binary, data):
    if not 0 < len(data) <= 16384:
        raise ValueError()
    result = subprocess.run([binary.resolve(strict=True), "plan-public"], input=data,
                            capture_output=True, check=True, close_fds=True, env={}, timeout=60)
    if result.stderr or not result.stdout:
        raise ValueError()
    return result.stdout


if __name__ == "__main__":
    try:
        if len(sys.argv) != 2:
            raise ValueError()
        sys.stdout.buffer.write(probe(Path(sys.argv[1]), sys.stdin.buffer.read(16385)))
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError):
        sys.exit("Isolated public plan probe failed")
