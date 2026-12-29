#!/usr/bin/env python3
"""Compare pinned extraction on paired hashed requirements, without running hashin."""
import argparse
import base64
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import zipfile

from compare import REVISION, load, require
from groups_oracle import verify

HERE = Path(__file__).resolve().parent
FIXTURE = HERE.parent / "tests/support/pip_hashes.json"
CAPTURE = HERE / "pip_hash_reference.json"
FILE = "requirements.txt"
PROBE = """
import {readFileSync} from 'node:fs';
import {extractPackageFile} from './lib/modules/manager/pip_requirements/extract.ts';
const rows = JSON.parse(readFileSync(0,'utf8')).map(source =>
  extractPackageFile(source).deps.map(dep => ({
    name:dep.depName, package:dep.packageName, datasource:dep.datasource,
    constraint:dep.currentValue, version:dep.currentVersion, skip:dep.skipReason
  })));
console.log(JSON.stringify({rows}));
"""


def capture(root):
    verify(root)
    fixture = load(FIXTURE.read_bytes())
    texts = [fixture["request"]["files"][FILE], fixture["expected"][FILE]]
    result = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        input=json.dumps(texts).encode(), cwd=root, check=True, capture_output=True, timeout=120,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"})
    ref = load(result.stdout)
    ref.update(revision=REVISION, fixture_sha256=hashlib.sha256(FIXTURE.read_bytes()).hexdigest())
    return ref


def check_pair(row, side, version):
    name = row["package"]
    stem = name.replace("-", "_") + "-" + version
    files = row[side]
    require(len(files) == (2 if name == "sample-lib" else 1))
    for i, item in enumerate(files):
        data = base64.b64decode(item["data_base64"], validate=True)
        require(item["yanked"] is False and hashlib.sha256(data).hexdigest() == item["sha256"])
        if i == 0:
            require(item["filename"] == stem + "-py3-none-any.whl")
            with zipfile.ZipFile(io.BytesIO(data)) as wheel:
                metadata = wheel.read(stem + ".dist-info/METADATA")
        else:
            require(item["filename"] == stem + ".tar.gz")
            with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as dist:
                metadata = dist.extractfile(stem + "/PKG-INFO").read(1024)
        require(metadata == f"Metadata-Version: 2.1\nName: {name}\nVersion: {version}\n".encode())


def replay(binary, ref):
    require(ref["revision"] == REVISION)
    require(ref["fixture_sha256"] == hashlib.sha256(FIXTURE.read_bytes()).hexdigest())
    fixture = load(FIXTURE.read_bytes())
    req = fixture["request"]
    group = req["group"]

    def run(args, data):
        result = subprocess.run([binary, *args], env={}, input=json.dumps(data).encode(),
                                capture_output=True, check=True, timeout=20)
        require(not result.stderr)
        return load(result.stdout)

    releases = {"pypi:" + d["dep"]["name"]: [d["next"]] for d in group["updates"]}
    for (side, version, files), rows in zip(
        [("old", "1.0.0", req["files"]), ("new", "1.1.0", fixture["expected"])], ref["rows"], strict=True
    ):
        inspection = run(["inspect-pip-hashes"], dict(
            schema=1, files=files, config='{"groupName":"weekly"}', releases=releases))
        require(inspection["hashes"] == 3 and len(rows) == 2)
        require(inspection["groups"] == ([group] if side == "old" else []))
        require(inspection["source_sha256"] == hashlib.sha256(files[FILE].encode()).hexdigest())
        for dep, pair, upstream in zip(inspection["dependencies"], req["trusted"], rows, strict=True):
            name = pair["package"]
            require(dep == dict(manager="pip_requirements", datasource="pypi", current=version,
                                file=FILE, name=name))
            require(upstream == dict(name=name, package=name, datasource="pypi",
                                     version=version, constraint="==" + version))
            check_pair(pair, side, version)
    require(run(["verify-pip-hashes", group["name"], req["revision"]], req) == fixture["expected"])
    return dict(declarations=4, verified_payloads=6, grouped_updates=2, installer_invocations=0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--root", type=Path, help="pinned Renovate source checkout")
    args = parser.parse_args()
    try:
        ref = load(CAPTURE.read_bytes())
        report = replay(args.binary.resolve(strict=True), ref)
        if args.root:
            require(capture(args.root) == ref)
        print(json.dumps(dict(report, pinned_source_checked=bool(args.root))))
    except (OSError, ValueError, TypeError, KeyError, tarfile.TarError, zipfile.BadZipFile, subprocess.SubprocessError):
        sys.exit("hashed requirement replay failed")


if __name__ == "__main__":
    main()
