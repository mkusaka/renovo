#!/usr/bin/python3 -IS
"""Offline v1 comparison peer for strict Python requirements pins on Linux."""
import json
import re
import sys

LIMIT = 16 * 1024 * 1024
FIELDS = {
    "describe": {"op"},
    "extract": {"op", "file", "contents"},
    "edit": {"op", "update", "contents"},
    "releases": {"op", "datasource", "body"},
}
MANAGERS = {"requirements.txt": "pip_requirements", "requirements.in": "pip-compile"}
VERSION = re.compile(r"(?:0|[1-9][0-9]{0,17})(?:\.(?:0|[1-9][0-9]{0,17})){2}")
PIN = re.compile(r"[ \t]*([a-zA-Z0-9][a-zA-Z0-9._-]*)(?:\[[a-zA-Z0-9_, .-]+\])?"
                 r"[ \t]*==[ \t]*([0-9.]+)[ \t]*(?:;[^#\r\n\\]*)?(?:#[^\r\n]*)?")


def require(condition):
    if not condition:
        raise ValueError


def unique(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result)
        result[key] = value
    return result


def parse(text):
    return json.loads(text, object_pairs_hook=unique)


def version(value):
    require(VERSION.fullmatch(value))
    return tuple(map(int, value.split(".")))


def pins(file, text):
    require(len(file) <= 512 and len(text) <= 2**20 and text.count("\n") <= 16384)
    parts = file.split("/")
    require(all(re.fullmatch(r"[A-Za-z0-9_-][A-Za-z0-9._-]*", part) for part in parts))
    manager = MANAGERS[parts[-1]]
    offset = 0
    seen = set()
    for line in text.split("\n"):
        start = offset
        offset += len(line) + 1
        line = line.removesuffix("\r")
        if not line.strip(" \t") or line.lstrip(" \t").startswith("#"):
            continue
        match = PIN.fullmatch(line)
        require(match)
        name, current = match.groups()
        version(current)
        key = re.sub(r"[-_.]+", "-", name.lower())
        require(len(name) <= 256 and len(seen) < 4096 and key not in seen)
        seen.add(key)
        dep = dict(manager=manager, file=file, datasource="pypi", current=current, name=name)
        yield dep, start + match.start(2), start + match.end(2)


def releases(body):
    require(isinstance(body, str) and len(body) <= 2**20)
    page = parse(body)["releases"]
    require(isinstance(page, dict))
    versions = []
    for number, files in page.items():
        version(number)
        require(isinstance(files, list))
        available = False
        for item in files:
            require(isinstance(item, dict) and type(item.get("yanked", False)) is bool)
            available |= not item.get("yanked", False)
        if available:
            versions.append(number)
    return sorted(versions)


def answer(request):
    op = request["op"]
    require(set(request) == FIELDS[op])
    if op == "describe":
        return dict(op=op, operations=sorted(FIELDS), max_bytes=LIMIT)
    if op == "releases":
        require(request["datasource"] == "pypi")
        return dict(op=op, versions=releases(request["body"]))
    text = request["contents"]
    if op == "extract":
        return dict(op=op, dependencies=[dep for dep, _, _ in pins(request["file"], text)])
    update = request["update"]
    require(set(update) == {"dep", "next"})
    target, new = update["dep"], update["next"]
    require(version(new) > version(target["current"]))
    (start, end), = [(a, b) for dep, a, b in pins(target["file"], text) if dep == target]
    return dict(op=op, contents=text[:start] + new + text[end:])


def main():
    require(sys.argv[1:] == ["provider"])
    data = sys.stdin.buffer.read(LIMIT + 1)
    require(len(data) <= LIMIT)
    message = parse(data.decode("utf-8"))
    require(set(message) == {"id", "min_schema", "max_schema", "request"})
    for key, bits in (("id", 64), ("min_schema", 16), ("max_schema", 16)):
        require(type(message[key]) is int and 0 <= message[key] < 2**bits)

    def encode(result):
        return json.dumps(dict(schema=1, id=message["id"], result=result)).encode()

    rejected = encode({"Err": "rejected"})
    if message["min_schema"] <= 1 <= message["max_schema"]:
        try:
            frame = encode({"Ok": answer(message["request"])})
        except (ValueError, TypeError, KeyError, AttributeError, RecursionError):
            frame = rejected
    else:
        frame = encode({"Err": "unsupported_schema"})
    sys.stdout.buffer.write(frame if len(frame) <= LIMIT else rejected)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, TypeError, OSError, RecursionError):
        sys.exit(1)
