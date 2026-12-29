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
    data = sys.stdin.buffer.read(LIMIT + 1)
    assert len(data) <= LIMIT
    msg = json.loads(data)
    assert set(msg) == {"id", "min_schema", "max_schema", "request"}
    assert msg["min_schema"] == msg["max_schema"] == 1
    assert type(msg["id"]) is int and 1 <= msg["id"] < 2**64
    try:
        result = {"Ok": answer(msg["request"], mode)}
    except (ValueError, KeyError):
        result = {"Err": "rejected"}
    response = dict(schema=2 if mode == "future" else 1, id=msg["id"], result=result)
    raw = json.dumps(response, ensure_ascii=False, indent=1).encode()
    assert len(raw) <= LIMIT
    for start in range(0, len(raw), 997):
        sys.stdout.buffer.write(raw[start:start + 997])
        sys.stdout.buffer.flush()
    if mode == "exit-error":
        sys.exit(2)
    if mode == "delay-exit":
        # stdin/out refer to the same socket. Drop both to signal EOF before sleeping.
        os.close(0)
        os.close(1)
        time.sleep(30)


if __name__ == "__main__":
    main()
