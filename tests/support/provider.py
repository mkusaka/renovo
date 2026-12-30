#!/usr/bin/python3 -IS
"""Independent v1 test peer for the synthetic npm inputs in protocol_interop.rs."""
import json
import os
import sys
import time

LIMIT = 16 * 1024 * 1024
FIELDS = {
    "describe": {"op"},
    "extract": {"op", "file", "contents"},
    "edit": {"op", "contents", "update"},
    "releases": {"op", "datasource", "body"},
}


def dependencies(file, content):
    data = json.loads(content)["dependencies"]
    return [dict(name=name, current=value, manager="npm", datasource="npm", file=file)
            for name, value in data.items()]


def answer(request, mode):
    op = request["op"]
    assert set(request) == FIELDS[op]
    if op == "describe":
        return dict(op=op, max_bytes=LIMIT, operations=sorted(FIELDS))
    if op == "extract":
        return dict(op=op, dependencies=dependencies(request["file"], request["contents"]))
    if op == "releases":
        if request["datasource"] != "npm":
            raise ValueError
        return dict(op=op, versions=sorted(json.loads(request["body"])["versions"]))
    update = request["update"]
    assert set(update) == {"dep", "next"}
    dep = update["dep"]
    text = request["contents"]
    if dep not in dependencies(dep["file"], text):
        raise ValueError
    prefix = json.dumps(dep["name"]) + ": "
    old, new = (prefix + json.dumps(v) for v in (dep["current"], update["next"]))
    if text.count(old) != 1:
        raise ValueError
    return dict(op=op, contents=text.replace(old, new) + (" " if mode == "drift" else ""))


def main():
    assert sys.argv[1:] == ["provider"] and not os.listdir(".")
    assert not ({"HOME", "PATH", "RENOVO_SENTINEL"} & set(os.environ))
    mode = os.path.basename(sys.argv[0])
    if mode == "diagnostic-limit":
        for entry in os.listdir("/proc/self/fd"):
            if int(entry) > 2:
                try:
                    assert not os.get_inheritable(int(entry))
                except OSError as error:
                    assert error.errno == 9  # closed directory enumerator
        sys.stderr.buffer.write(b"x" * 65536)
        sys.stderr.buffer.flush()
    if mode == "diagnostic-before":
        sys.stderr.buffer.write(b"x" * (1 << 20))
        sys.stderr.buffer.flush()
    data = sys.stdin.buffer.read(LIMIT + 1)
    assert len(data) <= LIMIT
    msg = json.loads(data)
    assert set(msg) == {"id", "min_schema", "max_schema", "request"}
    assert msg["min_schema"] == msg["max_schema"] == 1
    assert type(msg["id"]) is int and 1 <= msg["id"] < 2**64
    if mode.startswith("loss-"):
        # This synthetic fixture records only IDs, operation names and digests.
        import hashlib
        import signal
        op = msg["request"]["op"]
        record = os.path.join(os.path.dirname(__file__), "calls")
        prior = []
        if os.path.isfile(record):
            with open(record, encoding="ascii") as stream:
                prior = [json.loads(row) for row in stream]
        entry = [msg["id"], op, hashlib.sha256(data).hexdigest()]
        with open(record, "a", encoding="ascii") as stream:
            print(json.dumps(entry), file=stream)
        if mode == "loss-replaced":
            # A fresh deployment must not receive the same request, even
            # when it contains byte-identical code and the same permissions.
            replacement = __file__ + ".new"
            with open(__file__, "rb") as source, open(replacement, "xb") as target:
                target.write(source.read())
            os.chmod(replacement, 0o700)
            os.replace(replacement, __file__)
            signal.raise_signal(signal.SIGTERM)
        if mode == "loss-permissions":
            os.chmod(__file__, 0o500)
        if mode == "loss-diagnostic":
            os.write(2, b"synthetic")
            signal.raise_signal(signal.SIGTERM)
        fail = ((mode == "loss-edit" and op == "edit" and entry not in prior
                 and not any(row[1] == "edit" for row in prior)) or
                (mode == "loss-twice" and entry not in prior) or mode == "loss-always")
        if mode == "loss-partial":
            os.write(1, b"{")
        if mode == "loss-status":
            sys.exit(1)
        if fail or mode == "loss-partial":
            signal.raise_signal(signal.SIGTERM)
    try:
        result = {"Ok": answer(msg["request"], mode)}
    except (ValueError, KeyError):
        result = {"Err": "rejected"}
    response = dict(schema=2 if mode == "future" else 1, id=msg["id"], result=result)
    raw = json.dumps(response, ensure_ascii=False, indent=1).encode()
    assert len(raw) <= LIMIT
    if mode == "truncated":
        raw = raw[:-1]
    if mode in ("full", "overflow"):
        with open(os.path.join(os.path.dirname(__file__), "started"), "x") as marker:
            marker.write(str(os.getpid()))
        sys.stdout.buffer.write(raw)
        remaining = LIMIT - len(raw)
        while remaining:
            size = min(remaining, 32749)
            sys.stdout.buffer.write(b" " * size)
            remaining -= size
        if mode == "overflow":
            sys.stdout.buffer.write(b" ")
            sys.stdout.buffer.flush()
            time.sleep(30)
        return
    for start in range(0, len(raw), 997):
        sys.stdout.buffer.write(raw[start:start + 997])
        sys.stdout.buffer.flush()
    if mode == "diagnostic-after":
        sys.stderr.buffer.write(b"x" * 65537)
        sys.stderr.buffer.flush()
    if mode == "exit-error":
        sys.exit(2)
    if mode == "delay-exit":
        # stdin/out refer to the same socket. Drop both to signal EOF before sleeping.
        os.close(0)
        os.close(1)
        time.sleep(30)


if __name__ == "__main__":
    main()
