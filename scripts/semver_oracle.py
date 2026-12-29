#!/usr/bin/env python3
"""Compare a live, pinned Renovate SemVer provider with Renovo's offline planner."""

import argparse
import base64
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import tempfile
from urllib.request import urlopen

from upstream import REVISION

ARCHIVE_SHA256 = "bef5ec52209c2b47529063225aa64fb77cc768d61cc178d301be64a952a3556f"
PACKAGES = [
    ("@sindresorhus/is", "8.1.0", "node_modules"),
    ("semver", "7.8.6", "node_modules"),
    ("semver-stable", "3.0.0", "node_modules"),
    ("semver", "6.3.2", "node_modules/semver-stable/node_modules"),
]

CASES = [
    ("1.0.0", ["1.1.0", "1.0.1", "2.0.0"]),
    ("1.2.0", ["1.2.0", "1.2.1-beta.1", "1.1.9"]),
    ("0.0.1", ["0.0.2", "0.0.10", "0.0.9", "0.0.2"]),
    ("2.8.1", ["3.0.0-alpha", "2.9.0", "2.10.1", "invalid"]),
    ("9.1.3", ["9.1.4", "10.0.0", "10.0.1"]),
    ("3.0.0", []),
]

PROBE = """
import { readFileSync } from 'node:fs';
import semver from './lib/modules/versioning/semver/index.ts';
const cases = JSON.parse(readFileSync(0, 'utf8'));
const results = cases.map(([current, releases]) => {
    const next = semver.getSatisfyingVersion(releases, '*');
    if (next === null || !semver.isGreaterThan(next, current)) return null;
    return semver.getNewValue({currentValue: current, currentVersion: current, newVersion: next});
});
console.log(JSON.stringify(results));
"""


def archive(url, directory, name):
    if directory:
        return (directory / name).read_bytes()
    with urlopen(url, timeout=90) as response:
        return response.read(16 * 1024 * 1024)


SOURCE_FILES = {
    "pnpm-lock.yaml", "package.json", "lib/modules/versioning/semver/index.ts",
    "lib/util/string.ts", "lib/util/regex.ts", "lib/constants/error-messages.ts",
    "lib/expose.ts", "lib/util/env.ts", "lib/util/cache/memory/index.ts", "lib/util/object.ts",
}


def unpack(contents, target, prefix="package", selected=None):
    with tarfile.open(fileobj=io.BytesIO(contents), mode="r:gz") as package:
        for item in package:
            if not item.isfile():
                continue
            folder, _, member = item.name.partition("/")
            if folder != prefix or not member:
                raise ValueError("unexpected archive layout")
            if selected is not None and member not in selected:
                continue
            package.extract(item.replace(name=member), target, filter="data")


def prepare(root, directory):
    url = f"https://codeload.github.com/renovatebot/renovate/tar.gz/{REVISION}"
    source = archive(url, directory, "renovate.tgz")
    if hashlib.sha256(source).hexdigest() != ARCHIVE_SHA256:
        raise ValueError("source archive hash mismatch")
    unpack(source, root, f"renovate-{REVISION}", SOURCE_FILES)
    lock = (root / "pnpm-lock.yaml").read_text(encoding="utf-8")
    for package, version, parent in PACKAGES:
        key = re.escape(f"{package}@{version}")
        match = re.search(rf"^  '?{key}'?:\n    resolution: {{integrity: sha512-([^}}]+)}}", lock, re.M)
        if not match:
            raise ValueError("dependency absent from pinned lock")
        name = f"{package.split('/')[-1]}-{version}.tgz"
        data = archive(f"https://registry.npmjs.org/{package}/-/{name}", directory, name)
        if hashlib.sha512(data).digest() != base64.b64decode(match[1], validate=True):
            raise ValueError("dependency hash mismatch")
        unpack(data, root / parent / package)


def probe(root):
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true"},
        input=json.dumps(CASES), text=True, capture_output=True, timeout=60, check=True,
    )
    return json.loads(proc.stdout)


def plan(binary, current, releases):
    snapshot = {
        "files": {"package.json": json.dumps({"dependencies": {"widget": current}})},
        "config": "{separateMajorMinor:false}",
        "releases": {"npm:widget": releases},
    }
    proc = subprocess.run([binary, "plan"], input=json.dumps(snapshot), text=True,
                          capture_output=True, timeout=60, check=True)
    report = json.loads(proc.stdout)
    if report["schema"] != 1 or report["dependencies"] != 1 or report["warnings"]:
        raise ValueError("unexpected planner report")
    choices = [u["next"] for group in report["groups"]
               for job in group["jobs"] for u in job["updates"]]
    if len(choices) > 1:
        raise ValueError("unexpected split")
    return choices[0] if choices else None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", default="renovo")
    parser.add_argument("--archives", type=Path, help="Use previously downloaded tarballs only")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        prepare(root, args.archives)
        expected = probe(root)
    actual = [plan(args.binary, current, releases) for current, releases in CASES]
    results = [
        {"current": current, "releases": releases, "upstream": left, "renovo": right}
        for (current, releases), left, right in zip(CASES, expected, actual, strict=True)
    ]
    print(json.dumps({"revision": REVISION, "provider": "semver", "results": results}, indent=2))
    return int(expected != actual)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError, TypeError, tarfile.TarError, subprocess.SubprocessError) as exc:
        print(f"SemVer capture failed ({type(exc).__name__})", file=sys.stderr)
        sys.exit(2)
