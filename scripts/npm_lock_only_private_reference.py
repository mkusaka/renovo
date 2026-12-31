"""Run fixed npm lock-only comparator in a private loopback/mount namespace."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from helm_https_mirror_reference import SETUP
from yarn_classic_frozen_reference import RUNTIME_LIBS
from npm_lock_only_tool_pin import ARCHIVE_SHA256, ARCHIVE_SIZE, MEMBERS

ROSTER_SHA = "252b665287d53f50882aeec36d05f2a8d4177c4508be09698187d07e0f18b83b"
NODE_SHA = "a7ec1b37e6ff9d187e4198c5b6df9a4eb1c74dd31804fb3bac55cc4ceca1ac01"
PYTHON_SHA = "ffa91f4fb142089dcfe1b2b874ce8641ef1a6f55c2505b8a81ca687ed7b8e796"
LIBS = ("/lib/x86_64-linux-gnu/libutil.so.1",
        "/lib/x86_64-linux-gnu/librt.so.1",
        "/lib/x86_64-linux-gnu/libpcre2-8.so.0",
        "/lib/x86_64-linux-gnu/libz.so.1")
PRECHECK = r"""
import errno,os,sys
from pathlib import Path
assert all(os.readlink('/proc/self/ns/'+name)!=host for name,host in zip(('net','mnt','pid'),sys.argv[1:],strict=True))
status=Path('/proc/self/status').read_text()
assert next(line.split(':',1)[1].strip() for line in status.splitlines() if line.startswith('CapEff:')).strip('0')==''
assert next(line.split(':',1)[1].strip() for line in status.splitlines() if line.startswith('NoNewPrivs:'))=='1'
interfaces=[line.split(':',1)[0].strip() for line in Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in line]
assert interfaces==['lo'] and len(Path('/proc/net/route').read_text().splitlines())==1
assert all(not Path(path).exists() for path in ('/workspace','/home','/root','/var','/etc'))
assert not list(Path('/python/lib/python3.12/site-packages').iterdir())
for path in ('/npm/bin/npm-cli.js','/runtime/node','/usr/bin/git','/scripts/npm_lock_only_artifacts.py','/native/renovo'):
    try:
        fd=os.open(path,os.O_RDWR); os.close(fd); raise AssertionError('writable trusted mount')
    except OSError as error:
        assert error.errno in (errno.EROFS,errno.EACCES,errno.EPERM,errno.ETXTBSY)
os.execv('/python/bin/python3.12',['/python/bin/python3.12','-B','/scripts/npm_lock_only_artifacts.py',
    '--npm','/runtime/npm','--binary','/native/renovo','--review-binary','/native/renovo'])
"""


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify_tool(archive, npm):
    assert archive.stat().st_size == ARCHIVE_SIZE and sha(archive) == ARCHIVE_SHA256
    files = []
    for path in npm.rglob("*"):
        assert not path.is_symlink()
        if path.is_file():
            files.append((path.relative_to(npm).as_posix(), sha(path)))
        else:
            assert path.is_dir()
    files.sort()
    assert len(files) == MEMBERS
    assert hashlib.sha256(json.dumps(files, separators=(",", ":")).encode()).hexdigest() == ROSTER_SHA


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, required=True)
    parser.add_argument("--npm-root", type=Path, required=True)
    parser.add_argument("--node", type=Path, required=True)
    parser.add_argument("--python", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    archive, npm, node, python, binary = (getattr(args, key).resolve(strict=True)
                                          for key in ("archive", "npm_root", "node", "python", "binary"))
    verify_tool(archive, npm)
    assert sha(node) == NODE_SHA and sha(python) == PYTHON_SHA
    stdlib = python.parent.parent / "lib/python3.12"
    assert (stdlib / "os.py").is_file()
    scripts = Path(__file__).resolve().parent
    host = [os.readlink(f"/proc/self/ns/{name}") for name in ("net", "mnt", "pid")]
    with tempfile.TemporaryDirectory(prefix="renovo-npm-private-runner-") as tmp:
        empty = Path(tmp) / "empty"
        empty.mkdir()
        cmd = ["/usr/bin/unshare", "-Urn", "--", "/usr/bin/python3", "-I", "-c", SETUP,
               host[0], "/usr/bin/bwrap", "--unshare-user", "--disable-userns", "--assert-userns-disabled",
               "--unshare-pid", "--unshare-ipc", "--unshare-uts", "--unshare-cgroup-try", "--share-net",
               "--die-with-parent", "--new-session", "--cap-drop", "ALL", "--clearenv",
               "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp",
               "--ro-bind", str(npm), "/npm", "--ro-bind", str(node), "/runtime/node",
               "--symlink", "/npm/bin/npm-cli.js", "/runtime/npm",
               "--ro-bind", str(python), "/python/bin/python3.12",
               "--ro-bind", str(stdlib), "/python/lib/python3.12",
               "--ro-bind", str(empty), "/python/lib/python3.12/site-packages",
               "--ro-bind", str(binary), "/native/renovo",
               "--ro-bind", "/usr/bin/git", "/usr/bin/git", "--ro-bind", "/usr/bin/env", "/usr/bin/env"]
        for script in ("npm_lock_only_artifacts.py", "compare.py", "upstream.py"):
            cmd.extend(("--ro-bind", str(scripts / script), "/scripts/" + script))
        for library in RUNTIME_LIBS + LIBS:
            cmd.extend(("--ro-bind", library, library))
        for key, value in {"PATH": "/runtime:/usr/bin:/bin", "TMPDIR": "/tmp",
                           "PYTHONNOUSERSITE": "1", "PYTHONDONTWRITEBYTECODE": "1"}.items():
            cmd.extend(("--setenv", key, value))
        cmd.extend(("--remount-ro", "/", "--chdir", "/tmp",
                    "/python/bin/python3.12", "-B", "-S", "-c", PRECHECK, *host))
        result = subprocess.run(cmd, cwd=tmp, env={}, input=b"", capture_output=True, timeout=180)
        if result.returncode:
            raise RuntimeError(("private npm comparator", result.stderr.decode(errors="replace")))
        assert not result.stderr
        report = json.loads(result.stdout)
        report.update({"private_network_and_mount_preflight": True, "tool_archive_sha256": ARCHIVE_SHA256,
                       "tool_roster_sha256": ROSTER_SHA, "node_sha256": NODE_SHA,
                       "python_sha256": PYTHON_SHA, "binary_sha256": sha(binary)})
        print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
