"""Check provisioned provider binaries against a fixed v1 consumer contract."""
import argparse
import json
import os
import selectors
import signal
import time
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from compare import load, require


def vectors():
    describe = {"op": "describe"}
    body = '{"dependencies":{"demo":"1.0.0"}}'
    dep = dict(manager="npm", datasource="npm", file="package.json", name="demo", current="1.0.0")
    extract = dict(op="extract", file="package.json", contents=body)
    edit = dict(op="edit", contents=body, update=dict(dep=dep, next="1.1.0"))
    yield 1, 1, describe, {"Ok": dict(op="describe", max_bytes=16777216,
                                       operations=["describe", "extract", "edit", "releases"])}
    yield 0, 1, extract, {"Ok": dict(op="extract", dependencies=[dep])}
    yield 1, 65535, edit, {"Ok": dict(op="edit", contents=body.replace("1.0.0", "1.1.0"))}
    yield 0, 65535, dict(op="releases", datasource="npm",
                         body='{"versions":{"1.1.0":{},"1.0.0":{}}}'), {
                             "Ok": dict(op="releases", versions=["1.0.0", "1.1.0"])}
    yield 0, 0, describe, {"Err": "unsupported_schema"}
    yield 2, 3, describe, {"Err": "unsupported_schema"}
    yield 2, 1, describe, {"Err": "unsupported_schema"}
    yield 1, 1, dict(extract, file="../package.json"), {"Err": "invalid_path"}
    yield 1, 1, dict(extract, contents="{"), {"Err": "rejected"}


def exchange(path, directory, data, timeout=15):
    # These contract requests are much smaller than an empty POSIX pipe.
    # The protocol's 16 MiB production limit is unnecessary for this corpus.
    require(0 < len(data) <= 512)
    deadline = time.monotonic() + timeout
    command = [str(path), "provider"]
    with subprocess.Popen(command, env={}, cwd=directory, bufsize=0, start_new_session=True,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
        try:
            require(child.stdin.write(data) == len(data))
            child.stdin.close()
            outputs = {child.stdout: bytearray(), child.stderr: bytearray()}
            with selectors.DefaultSelector() as poll:
                for stream in outputs:
                    poll.register(stream, selectors.EVENT_READ)
                while poll.get_map():
                    remaining = deadline - time.monotonic()
                    if remaining <= 0 or not (events := poll.select(remaining)):
                        raise ValueError("provider timed out")
                    for key, _ in events:
                        stream = key.fileobj
                        chunk = os.read(stream.fileno(), 4096)
                        if not chunk:
                            poll.unregister(stream)
                            continue
                        require(len(outputs[stream]) + len(chunk) <= 65536)
                        outputs[stream].extend(chunk)
            status = child.wait(timeout=max(0, deadline - time.monotonic()))
            return subprocess.CompletedProcess(command, status, bytes(outputs[child.stdout]),
                                               bytes(outputs[child.stderr]))
        finally:
            if child.returncode is None:
                try:
                    os.killpg(child.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass


def verify(binary):
    path = Path(binary).resolve(strict=True)
    with TemporaryDirectory() as directory:
        count = 0
        for lower, upper, request, expected in vectors():
            identifier = (1 << 64) - 1 - count
            raw = json.dumps(dict(min_schema=lower, max_schema=upper, id=identifier,
                                  request=request)).encode()
            proc = exchange(path, directory, raw)
            require(proc.returncode == 0 and not proc.stderr)
            result = load(proc.stdout)
            require(type(result["id"]) is int and type(result["schema"]) is int)
            require(result == dict(id=identifier, schema=1, result=expected))
            count += 1
        for bad in (b"{", b"{}", b'{"id":1,"min_schema":1,"max_schema":1,"request":{"op":"unknown"}}'):
            proc = exchange(path, directory, bad)
            require(proc.returncode != 0 and not proc.stdout)
            count += 1
        return count


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binaries", nargs="+")
    args = parser.parse_args()
    try:
        print(json.dumps({"binaries": len(args.binaries),
                          "exchanges": sum(verify(binary) for binary in args.binaries)}))
    except (ValueError, TypeError, KeyError, OSError, subprocess.SubprocessError):
        sys.exit("Provider contract failed")
