"""Stage only digest-pinned public fixture bytes, without checking out executable code."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory
from urllib.parse import quote, urlsplit
import time

from compare import load, require
from homebrew_replay import FORMULA, SNAPSHOTS
from public_history import CASES, MODI_HISTORY

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures"
LIMIT = 16 << 20


def inventory(name):
    return load((FIXTURES / ("public-" + name + ".json")).read_bytes())


def plan(refs):
    inputs = {}

    def add(directory, project, commit, files, *, npm=False):
        require(all(re.fullmatch(r"[a-z0-9][a-z0-9-]*", n) for n in (directory, project)))
        require(re.fullmatch("(?:[0-9a-f]{40}|[0-9a-f]{64})", commit))
        for path, sha256 in files.items():
            require(all(part not in (".", "..") and re.fullmatch(r"[.a-zA-Z0-9_-]+", part)
                        for part in path.split("/")))
            require(re.fullmatch("[a-f0-9]{64}", sha256))
            key = Path("npm" if npm else "corpus") / directory / path
            require(key not in inputs)
            inputs[key] = (f"https://raw.githubusercontent.com/mkusaka/{project}/{commit}/{quote(path)}",
                           sha256)

    def history(label, project, path, case):
        revision = case["merge"]
        for side, commit in (("before", refs["parents"][revision]), ("after", revision)):
            add(label + "-" + side, project, commit, {path: case[side]})

    base = inventory("corpus")
    require(base.keys() == refs["projects"].keys())
    for project, case in base.items():
        add(project, project, refs["projects"][project], case["files"])
    for project, case in inventory("bun-graphs").items():
        add(project, project, case["ref"], case["files"])
    for project, case in inventory("npm-graph").items():
        add(project, project, case["commit"], case["files"], npm=True)
        if "before_rename" in case:
            before = case["before_rename"]
            require(before["files"]["package-lock.json"] == case["files"]["package-lock.json"])
            add(project + "-before-rename", project, before["commit"],
                {"package.json": before["files"]["package.json"]}, npm=True)
    for directory, commit, digest, _ in SNAPSHOTS:
        add(directory, "homebrew-tap", commit, {FORMULA: digest})
    for project, (merge, before, after) in CASES.items():
        history(project, project, "go.mod", dict(merge=merge, before=before, after=after))
    for label, (commit, digest) in MODI_HISTORY.items():
        add(label, "modi", commit, {"go.mod": digest})
    for name in ("actions-history", "docker-history"):
        for label, case in inventory(name).items():
            history(label, label.rsplit("-pr", 1)[0], case["path"], case)
    npm = inventory("history-npm")
    require(npm["repository"].startswith("mkusaka/"))
    for label, case in npm["cases"].items():
        history(label, npm["repository"].split("/")[1], "package.json", case)
    return inputs


def fetch(url):
    # A clean environment, disabled curlrc and a fixed HTTPS host keep the
    # public fixture fetch independent of operator GitHub authentication.
    env = {}
    for key in ("HTTPS_PROXY", "https_proxy", "SSL_CERT_FILE"):
        value = os.environ.get(key)
        if value:
            if key != "SSL_CERT_FILE":
                proxy = urlsplit(value)
                require(proxy.scheme in ("http", "https") and proxy.hostname and
                        proxy.username is None and not proxy.query and not proxy.fragment
                        and proxy.path in ("", "/"))
            env[key] = value
    # Start a fresh pipe for each attempt. Curl's internal retry can append
    # a successful response to an earlier error body on non-seekable output.
    for attempt in range(3):
        try:
            response = subprocess.run(
                ["/usr/bin/curl", "-q", "--silent", "--globoff", "--proto", "=https",
                 "--max-time", "30", "--max-redirs", "0", "--max-filesize", str(LIMIT),
                 "--write-out", "%{http_code}", url],
                env=env, stdin=subprocess.DEVNULL, capture_output=True, check=True, timeout=35)
            status = response.stdout[-3:]
            if status == b"200":
                require(len(response.stdout) <= LIMIT + 3)
                return response.stdout[:-3]
            require(status in (b"408", b"429", b"500", b"502", b"503", b"504"))
        except subprocess.CalledProcessError as error:
            require(error.returncode in (6, 7, 28, 52, 56))
        if attempt < 2:
            time.sleep(1 << attempt)
    raise ValueError("public input unavailable")


def stage(destination, inputs, read=fetch):
    require(inputs and not os.path.lexists(destination))
    with TemporaryDirectory(dir=destination.parent) as temp:
        root = Path(temp) / "data"
        root.mkdir(mode=0o700)

        def store(item):
            relative, (url, digest) = item
            require(not relative.is_absolute() and ".." not in relative.parts)
            content = read(url)
            require(len(content) <= LIMIT and hashlib.sha256(content).hexdigest() == digest)
            target = root / relative
            target.parent.mkdir(parents=True, exist_ok=True)
            with target.open("xb") as stream:
                stream.write(content)
            return len(content)

        with ThreadPoolExecutor(max_workers=4) as pool:
            size = sum(pool.map(store, inputs.items()))
        require(not os.path.lexists(destination))
        root.rename(destination)
    return {"files": len(inputs), "bytes": size}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    try:
        print(json.dumps(stage(args.destination, plan(inventory("refs")))))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Could not verify the complete public corpus")
