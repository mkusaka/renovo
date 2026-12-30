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
    require(0 < len(data) <= 512)
    return _bounded([str(path), "provider"], directory, data, timeout)


def check_provider(client, peer, directory, snapshot, timeout=90):
    require(0 < len(snapshot) <= 16 << 20)
    return _bounded([str(client), "check-provider", str(peer)], directory, snapshot, timeout)


def _bounded(command, directory, data, timeout):
    deadline = time.monotonic() + timeout
    with subprocess.Popen(command, env={}, cwd=directory, bufsize=0, start_new_session=True,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
        try:
            # Matrix snapshots exceed pipe capacity on some runners. Drain
            # early output while sending input under the same deadline.
            pending = memoryview(data)
            os.set_blocking(child.stdin.fileno(), False)
            outputs = {child.stdout: bytearray(), child.stderr: bytearray()}
            with selectors.DefaultSelector() as poll:
                poll.register(child.stdin, selectors.EVENT_WRITE)
                for stream in outputs:
                    poll.register(stream, selectors.EVENT_READ)
                while poll.get_map():
                    remaining = deadline - time.monotonic()
                    if remaining <= 0 or not (events := poll.select(remaining)):
                        raise ValueError("provider timed out")
                    for key, _ in events:
                        stream = key.fileobj
                        if stream is child.stdin:
                            try:
                                written = os.write(stream.fileno(), pending[:16384])
                            except BlockingIOError:
                                continue
                            require(written > 0)
                            pending = pending[written:]
                            if not pending:
                                poll.unregister(stream)
                                stream.close()
                            continue
                        budget = 65536 - len(outputs[stream])
                        chunk = os.read(stream.fileno(), min(4096, budget + 1))
                        if not chunk:
                            poll.unregister(stream)
                            continue
                        require(len(chunk) <= budget)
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


def extra_fields():
    dep = dict(manager="npm", datasource="npm", file="package.json", name="demo", current="1.0.0")
    edit = dict(op="edit", contents='{"dependencies":{"demo":"1.0.0"}}')
    yield dict(op="describe", extra=True)
    yield dict(edit, update=dict(dep=dep, next="1.1.0", extra=True))
    yield dict(edit, update=dict(dep=dict(dep, extra=True), next="1.1.0"))


def malformed_records():
    # Preserve the exact field order a positional serde struct would accept.
    # Valid values throughout make each test sensitive to its record shape.
    dep = dict(current="1.0.0", datasource="npm", file="package.json", manager="npm", name="demo")
    update = dict(dep=dep, next="1.1.0")
    edit = dict(op="edit", contents='{"dependencies":{"demo":"1.0.0"}}', update=update)
    envelope = dict(min_schema=1, max_schema=1, id=0, request=edit)

    def encode(value):
        return json.dumps(value, separators=(",", ":")).encode()

    yield encode(list(envelope.values()))
    yield encode(dict(envelope, request=["describe"]))
    yield encode(dict(envelope, request=dict(edit, update=list(update.values()))))
    positional = dict(update, dep=list(dep.values()))
    yield encode(dict(envelope, request=dict(edit, update=positional)))
    raw = encode(envelope)
    for key, duplicate in [
        (b'"id":', br'"i\u0064":1,'),
        (b'"op":', br'"\u006fp":"edit",'),
        (b'"next":', br'"ne\u0078t":"1.1.0",'),
        (b'"name":', br'"na\u006de":"other",'),
    ]:
        require(raw.count(key) == 1)
        yield raw.replace(key, duplicate + key)
    # A schema mismatch cannot turn malformed input into a valid response.
    yield encode(dict(envelope, min_schema=2, max_schema=2, request=["describe"]))
    yield encode(dict(envelope, min_schema=2, max_schema=2, id=1 << 64))
    yield encode(dict(envelope, min_schema=65536))
    yield encode(dict(envelope, max_schema=1.0))
    yield raw + b"{}"
    yield raw + b"\xff"


def verify_boundaries(binary, *, malformed_stderr=b""):
    path = Path(binary).resolve(strict=True)
    count = 0
    with TemporaryDirectory() as directory:
        for raw in malformed_records():
            proc = exchange(path, directory, raw)
            require(proc.returncode == 1 and not proc.stdout and proc.stderr == malformed_stderr)
            count += 1
        # Contrast structurally invalid frames with well-formed conflicts.
        # Schema negotiation must take priority over domain validation.
        request = dict(op="extract", file="../package.json", contents="{")
        for lower, error in [(2, "unsupported_schema"), (1, "invalid_path")]:
            frame = dict(id=0, min_schema=lower, max_schema=65535, request=request)
            proc = exchange(path, directory, json.dumps(frame).encode())
            require(proc.returncode == 0 and not proc.stderr)
            reply = load(proc.stdout)
            require(type(reply["schema"]) is int and type(reply["id"]) is int)
            require(reply == dict(schema=1, id=0, result={"Err": error}))
            count += 1
    return count


def verify(binary, *, strict=False, before=lambda _index: None):
    path = Path(binary).resolve(strict=True)
    with TemporaryDirectory() as directory:
        count = 0
        for lower, upper, request, expected in vectors():
            identifier = (1 << 64) - 1 - count
            raw = json.dumps(dict(min_schema=lower, max_schema=upper, id=identifier,
                                  request=request)).encode()
            before(count)
            proc = exchange(path, directory, raw)
            require(proc.returncode == 0 and not proc.stderr)
            result = load(proc.stdout)
            require(type(result["id"]) is int and type(result["schema"]) is int)
            require(result == dict(id=identifier, schema=1, result=expected))
            count += 1
        for bad in (b"{", b"{}", b'{"id":1,"min_schema":1,"max_schema":1,"request":{"op":"unknown"}}'):
            before(count)
            proc = exchange(path, directory, bad)
            require(proc.returncode != 0 and not proc.stdout)
            count += 1
        base = b'{"id":0,"min_schema":0,"max_schema":0,"request":{"op":"describe"}}'
        for key in (b'id', b'min_schema', b'max_schema'):
            raw = base.replace(b'"' + key + b'":0', b'"' + key + b'":-0')
            require(raw != base)
            before(count)
            proc = exchange(path, directory, raw)
            require(proc.returncode != 0 and not proc.stdout)
            count += 1
        if strict:
            for request in extra_fields():
                raw = json.dumps(dict(min_schema=1, max_schema=1, id=1, request=request)).encode()
                before(count)
                proc = exchange(path, directory, raw)
                require(proc.returncode != 0 and not proc.stdout)
                count += 1
        return count


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binaries", nargs="+")
    parser.add_argument("--strict", action="store_true", help="also require closed v1 object fields")
    args = parser.parse_args()
    try:
        print(json.dumps({"binaries": len(args.binaries),
                          "exchanges": sum(verify(binary, strict=args.strict) for binary in args.binaries)}))
    except (ValueError, TypeError, KeyError, OSError, subprocess.SubprocessError):
        sys.exit("Provider contract failed")
