"""Report ELF machine, highest numeric GLIBC symbol requirement and DT_RELR marker."""
import argparse
import json
import os
from pathlib import Path
import re
import selectors
import stat
import subprocess
import sys
import time


MACHINES = {62: "x86_64", 183: "aarch64"}
READELF = "/usr/bin/readelf"
MAX_OUTPUT = 4 << 20


def machine(header):
    if (len(header) != 20 or header[:7] != b"\x7fELF\x02\x01\x01"
            or int.from_bytes(header[16:18], "little") not in (2, 3)):
        raise ValueError("expected a little-endian ELF64 executable")
    return MACHINES[int.from_bytes(header[18:20], "little")]


def requirements(data):
    # Definitions and symbol table entries can mention versions this binary
    # does not require. Only count names in the version needs section.
    sections = re.split(rb"(?m)^Version needs section ", data)
    if len(sections) != 2:
        raise ValueError("missing or ambiguous requirements")
    needs = re.split(rb"(?m)^Version (?:definition|symbols) section ", sections[1])[0]
    declared = re.match(rb"'[^'\n]+' contains ([0-9]+) entr(?:y|ies):", needs)
    counts = re.findall(rb"(?m)^[ \t]*(?:0x)?[0-9a-fA-F]+: +Version: +1 +File: +\S+ +Cnt: +([0-9]+) *$", needs)
    names = re.findall(rb"(?m)^[ \t]*(?:0x)?[0-9a-fA-F]+: +Name: +(\S+) +Flags: +[^\n]+ +Version: +[0-9]+ *$", needs)
    if (not declared or len(counts) != int(declared[1]) or len(names) != sum(map(int, counts))
            or b"readelf:" in data):
        raise ValueError("incomplete version requirements")
    versions = []
    for name in names:
        if name == b"GLIBC_ABI_DT_RELR":
            continue
        if name.startswith(b"GLIBC_"):
            if not re.fullmatch(rb"GLIBC_[0-9]{1,4}(?:\.[0-9]{1,4}){1,2}", name):
                raise ValueError("unrecognized GLIBC requirement")
            versions.append(tuple(map(int, name[6:].split(b"."))))
    if not versions:
        raise ValueError("no numeric GLIBC requirement")
    return {"glibc_max": ".".join(map(str, max(versions))),
            "requires_dt_relr": b"GLIBC_ABI_DT_RELR" in names}


def version_info(fd):
    # A fixed program and inherited descriptor keep caller-provided paths
    # out of argv, including any readelf response-file syntax.
    command = [READELF, "--wide", "--version-info", "--", f"/proc/self/fd/{fd}"]
    with subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                          stderr=subprocess.STDOUT, env={"LC_ALL": "C"},
                          pass_fds=(fd,)) as child, selectors.DefaultSelector() as selector:
        deadline = time.monotonic() + 10
        output = bytearray()
        try:
            selector.register(child.stdout, selectors.EVENT_READ)
            while True:
                remaining = deadline - time.monotonic()
                if remaining <= 0 or not selector.select(remaining):
                    raise ValueError("inspection timeout")
                block = os.read(child.stdout.fileno(), 65536)
                if not block:
                    break
                if len(output) + len(block) > MAX_OUTPUT:
                    raise ValueError("inspection too large")
                output.extend(block)
            if child.wait(timeout=max(0, deadline - time.monotonic())) != 0:
                raise ValueError("inspection failed")
            return bytes(output)
        finally:
            if child.poll() is None:
                child.kill()


def inspect(path):
    if sys.platform != "linux":
        raise ValueError("Linux required")
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or not 64 <= info.st_size <= 128 << 20:
            raise ValueError("unsupported ELF input")
        arch = machine(os.read(fd, 20))
        return {"arch": arch, **requirements(version_info(fd))}
    finally:
        os.close(fd)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    args = parser.parse_args()
    try:
        print(json.dumps(inspect(args.binary), sort_keys=True))
    except (OSError, ValueError, KeyError, subprocess.SubprocessError):
        sys.exit("ELF requirements unavailable")


if __name__ == "__main__":
    main()
