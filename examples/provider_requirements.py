#!/usr/bin/python3 -IS
"""Offline v1 comparison peer for strict Python requirements pins on Linux."""
import json
import math
import re
import sys

LIMIT = 16 * 1024 * 1024
FIELDS = {
    "describe": {"op"},
    "extract": {"op", "file", "contents"},
    "edit": {"op", "update", "contents"},
    "releases": {"op", "datasource", "body"},
}
REQUIREMENTS = re.compile(r"requirements(?:[-._][A-Za-z0-9_]+)?\.txt")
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


def finite(text):
    value = float(text)
    require(math.isfinite(value))
    return value


def validate_page(value, depth=0):
    if type(value) is dict:
        require(depth < 127)
        for key, child in value.items():
            string(key)
            validate_page(child, depth + 1)
    elif type(value) is list:
        require(depth < 127)
        for child in value:
            validate_page(child, depth + 1)
    elif type(value) is str:
        string(value)


def unsigned(text):
    # int("-0") would silently erase the sign of a malformed integer.
    require(not text.startswith("-") and len(text) <= 20)
    return int(text)


def string(value):
    require(type(value) is str)
    if not value.isascii():
        value.encode("utf-8")


def decode(data):
    require(0 < len(data) <= LIMIT)
    message = json.loads(data.decode("utf-8"), object_pairs_hook=unique, parse_int=unsigned)
    require(type(message) is dict and set(message) == {"id", "min_schema", "max_schema", "request"})
    for key, bits in (("id", 64), ("min_schema", 16), ("max_schema", 16)):
        require(type(message[key]) is int and 0 <= message[key] < 2**bits)

    request = message["request"]
    require(type(request) is dict)
    require(set(request) == FIELDS[request["op"]])
    for key, value in request.items():
        if key != "update":
            string(value)
    if request["op"] == "edit":
        update = request["update"]
        require(type(update) is dict and set(update) == {"dep", "next"})
        string(update["next"])
        target = update["dep"]
        require(type(target) is dict and set(target) == {"file", "manager", "datasource", "name", "current"})
        for value in target.values():
            string(value)
    return message


def valid_path(request):
    if request["op"] == "edit":
        file = request["update"]["dep"]["file"]
    elif request["op"] == "extract":
        file = request["file"]
    else:
        return True
    return not (any(c in "\\:" or ord(c) < 32 or 127 <= ord(c) <= 159 for c in file)
                or any(p in ("", ".", "..") or p.rstrip(". ").lower() == ".git" for p in file.split("/")))


def version(value):
    require(VERSION.fullmatch(value))
    return tuple(map(int, value.split(".")))


def pins(file, text):
    require(len(file) <= 512 and len(text) <= 2**20 and text.count("\n") <= 16384)
    # Native lock review owns hash-bearing sources, even when the flag
    # occurs in a comment. The peer cannot regenerate artifact receipts.
    require("--hash" not in text and "--require-hashes" not in text)
    parts = file.split("/")
    require(all(re.fullmatch(r"[A-Za-z0-9_-][A-Za-z0-9._-]*", part) for part in parts))
    if parts[-1] == "requirements.in":
        manager = "pip-compile"
    else:
        require(REQUIREMENTS.fullmatch(parts[-1]))
        manager = "pip_requirements"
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
    data = json.loads(body, object_pairs_hook=unique, parse_int=finite, parse_float=finite, parse_constant=finite)
    validate_page(data)
    page = data["releases"]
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
    if op == "describe":
        return dict(op=op, operations=sorted(FIELDS), max_bytes=LIMIT)
    if op == "releases":
        require(request["datasource"] == "pypi")
        return dict(op=op, versions=releases(request["body"]))
    text = request["contents"]
    if op == "extract":
        return dict(op=op, dependencies=[dep for dep, _, _ in pins(request["file"], text)])
    update = request["update"]
    target, new = update["dep"], update["next"]
    require(version(new) > version(target["current"]))
    (start, end), = [(a, b) for dep, a, b in pins(target["file"], text) if dep == target]
    return dict(op=op, contents=text[:start] + new + text[end:])


def main():
    require(sys.argv[1:] == ["provider"])
    message = decode(sys.stdin.buffer.read(LIMIT + 1))

    def encode(result):
        return json.dumps(dict(schema=1, id=message["id"], result=result)).encode()

    rejected = encode({"Err": "rejected"})
    if not message["min_schema"] <= 1 <= message["max_schema"]:
        frame = encode({"Err": "unsupported_schema"})
    elif not valid_path(message["request"]):
        frame = encode({"Err": "invalid_path"})
    else:
        try:
            frame = encode({"Ok": answer(message["request"])})
        except (ValueError, TypeError, KeyError, AttributeError, RecursionError):
            frame = rejected
    sys.stdout.buffer.write(frame if len(frame) <= LIMIT else rejected)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, TypeError, KeyError, OSError, RecursionError):
        sys.exit(1)
