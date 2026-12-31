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
import tempfile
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


def reviewed_local(binary):
    fixture = load(FIXTURE.read_bytes())
    with tempfile.TemporaryDirectory(prefix="renovo-pip-review-") as scratch:
        root = Path(scratch)
        env = dict(PATH=os.environ["PATH"], GIT_CONFIG_NOSYSTEM="1",
                   GIT_CONFIG_GLOBAL=os.devnull, GIT_TERMINAL_PROMPT="0")
        def git_bytes(*args):
            return subprocess.run(["git","-c","user.name=Fixture","-c","user.email=fixture@example.invalid",
                                   "-c","commit.gpgSign=false",*args], cwd=root, env=env,
                                  capture_output=True,check=True,timeout=20).stdout
        def git(*args):
            return git_bytes(*args).decode().strip()
        def native(args, body=None, hold=None):
            out = subprocess.run([binary,*args],cwd=root,env=env,
                                input=json.dumps(body).encode() if body is not None else b"",
                                capture_output=True,timeout=20)
            if hold:
                require(out.returncode == 1 and not out.stdout and out.stderr == hold)
                return None
            require(out.returncode == 0 and not out.stderr)
            return load(out.stdout)
        req=fixture["request"]
        (root/FILE).write_bytes(req["files"][FILE].encode())
        (root/"notes.txt").write_bytes(b"base\n")
        git("init","-q","-b","main","--object-format=sha256")
        git("add",".")
        git("commit","-qm","independent inert review")
        base=git("rev-parse","HEAD")
        body=dict(req,revision=base)
        (root/FILE).write_bytes(b"dirty requirements\n")
        (root/"notes.txt").write_bytes(b"other staged input\n")
        git("add","notes.txt")
        status,index=git("status","--porcelain"),git("write-tree")
        branch=["branch-pip-hashes","weekly",base]
        first=native(branch,body)
        commit=first["commit"]
        tree=git("rev-parse",commit+"^{tree}")
        require(first["created"] is True and git("rev-parse",commit+"^")==base)
        require(git_bytes("show",f"{commit}:{FILE}")==fixture["expected"][FILE].encode())
        require(git("diff","--name-only",base,commit)==FILE)
        stage=["stage-check-pip-hashes","weekly",base,tree,commit]
        recovery=["restore-pip-hashes","weekly",base,tree,commit]
        expected=dict(files=1,tree=tree,commit=commit,revision=base,reviewed_only=True,remote_stage=False)
        require(native(stage,body)==expected)
        native(["stage-check",base,tree,commit],hold=b"renovo: remote state differs from approval\n")
        native(recovery,body,hold=b"renovo: hashed requirements restoration failed\n")
        require(native(["withdraw-local",base,tree,commit])==dict(restored=False,commit=commit))
        native(["restore-local",base,tree,commit],hold=b"renovo: hashed requirements require paired verification\n")
        native(stage,body,hold=b"renovo: hashed requirements reviewed local stage check failed\n")
        require(native(recovery,body)==dict(restored=True,commit=commit))
        require(native(stage,body)==expected)
        native(["stage-check",base,tree,commit],hold=b"renovo: remote state differs from approval\n")
        again=native(branch,body)
        require(again["created"] is False and again["commit"]==commit)
        require(git("rev-parse","HEAD")==base and git("status","--porcelain")==status
                and git("write-tree")==index)
    return dict(legacy_local_exact=1,legacy_reviewed_stages=2,legacy_reviewed_restore=1,
                generic_stage_holds=2,generic_restore_hold=1,withdrawn_review_hold=1,
                local_retry=1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--root", type=Path, help="pinned Renovate source checkout")
    parser.add_argument("--reviewed-local", action="store_true", help="also verify exact legacy receipt-bound local observation and recovery")
    args = parser.parse_args()
    try:
        ref = load(CAPTURE.read_bytes())
        report = replay(args.binary.resolve(strict=True), ref)
        if args.reviewed_local:
            report.update(reviewed_local(args.binary.resolve(strict=True)))
        if args.root:
            require(capture(args.root) == ref)
        print(json.dumps(dict(report, pinned_source_checked=bool(args.root))))
    except (OSError, ValueError, TypeError, KeyError, tarfile.TarError, zipfile.BadZipFile, subprocess.SubprocessError):
        sys.exit("hashed requirement replay failed")


if __name__ == "__main__":
    main()
