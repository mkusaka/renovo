#!/usr/bin/env python3
"""Compare version-catalog extraction and exact edits without executing Gradle."""
import argparse
import base64
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from xml.etree import ElementTree
import zipfile

from compare import REVISION, load, require
from groups_oracle import verify

HERE = Path(__file__).resolve().parent
FIXTURE = HERE.parent / "tests/support/gradle_verification.json"
REFERENCE = HERE / "gradle_reference.json"
CATALOG = "gradle/libs.versions.toml"
XML = "gradle/verification-metadata.xml"
PROBE = """
import {readFileSync} from 'node:fs';
import {parseCatalog} from './lib/modules/manager/gradle/extract/catalog.ts';
import {updateDependency} from './lib/modules/manager/gradle/update.ts';
const {file,original,updates}=JSON.parse(readFileSync(0,'utf8'));
let fileContent=original;
const extract=()=>parseCatalog(file,fileContent).deps;
const rows=()=>extract().map(dep=>({name:dep.depName,version:dep.currentValue}));
const before=rows();
for(const {dep,next} of updates){
  const matches=extract().filter(d=>d.depName===dep.name && d.currentValue===dep.current);
  if(matches.length!==1)throw Error('expected one catalog entry');
  fileContent=updateDependency({fileContent,upgrade:{...matches[0],newValue:next,updateType:'minor'}});
  if(!fileContent)throw Error('no edit');
}
console.log(JSON.stringify({before,after:rows(),catalog:fileContent}));
"""


def capture(root):
    verify(root)
    req = load(FIXTURE.read_bytes())["request"]
    probe = dict(file=CATALOG, original=req["files"][CATALOG], updates=req["group"]["updates"])
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(probe).encode(), check=True, timeout=120, capture_output=True,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"})
    result = load(proc.stdout)
    result.update(revision=REVISION, fixture_sha256=hashlib.sha256(FIXTURE.read_bytes()).hexdigest())
    return result


def check_artifacts(files, approvals, side, version):
    components = ElementTree.fromstring(files[XML]).findall(".//{*}component")
    for row in approvals:
        group, name = row["package"].split(":")
        node, = [item for item in components if item.attrib == dict(group=group, name=name, version=version)]
        require(len(node) == len(row[side]) == 2)
        for index, artifact in enumerate(row[side]):
            encoded = base64.b64decode(artifact["data_base64"], validate=True)
            digest = hashlib.sha256(encoded).hexdigest()
            require(digest == artifact["sha256"] == node[index][0].get("value"))
            require(artifact["filename"] == node[index].get("name"))
            if index == 0:
                with zipfile.ZipFile(io.BytesIO(encoded)) as jar:
                    require(jar.namelist() == ["META-INF/MANIFEST.MF"])
                    require(f"Implementation-Version: {version}\r\n".encode() in jar.read(jar.namelist()[0]))
            else:
                project = ElementTree.fromstring(encoded)
                for tag, expected in [("groupId", group), ("artifactId", name), ("version", version)]:
                    require(project.findtext("{*}" + tag) == expected)


def replay(binary, ref):
    require(ref["revision"] == REVISION)
    require(ref["fixture_sha256"] == hashlib.sha256(FIXTURE.read_bytes()).hexdigest())
    fixture = load(FIXTURE.read_bytes())
    req = fixture["request"]

    def run(args, data):
        proc = subprocess.run([binary, *args], env={}, input=json.dumps(data).encode(),
                              check=True, capture_output=True, timeout=30)
        require(not proc.stderr)
        return json.loads(proc.stdout)

    actual = run(["verify-gradle", "weekly", req["revision"]], req)
    require(actual == fixture["expected"] and actual[CATALOG] == ref["catalog"])
    for label, side, version, files in [("before", "old", "1.0.0", req["files"]), ("after", "new", "1.1.0", actual)]:
        deps = run(["extract"], dict(files=files, config="{}", releases={}))
        require(len(deps) == 2 and all(d["manager"] == "gradle" and d["datasource"] == "maven" for d in deps))
        require([dict(name=d["name"], version=d["current"]) for d in deps] == ref[label])
        check_artifacts(files, req["trusted"], side, version)
    return dict(catalog_edits=2, artifact_payloads=8, wrapper_invocations=0)


def reviewed_local(binary):
    sample=load(FIXTURE.read_bytes())
    for object_format in ("sha1","sha256"):
        with tempfile.TemporaryDirectory(prefix="renovo-gradle-reviewed-") as scratch:
            root=Path(scratch)
            env=dict(PATH=os.environ["PATH"],GIT_CONFIG_NOSYSTEM="1",
                     GIT_CONFIG_GLOBAL=os.devnull,GIT_TERMINAL_PROMPT="0")
            def git_bytes(*args):
                return subprocess.run(["git","-c","user.name=Fixture","-c","user.email=fixture@example.invalid",
                                       "-c","commit.gpgSign=false",*args],cwd=root,env=env,
                                      capture_output=True,check=True,timeout=20).stdout
            def git(*args):
                return git_bytes(*args).decode().strip()
            def write(path,source):
                target=root/path
                target.parent.mkdir(parents=True,exist_ok=True)
                target.write_bytes(source.encode())
            def native(args,body=None,hold=None):
                out=subprocess.run([binary,*args],cwd=root,env=env,
                                   input=json.dumps(body).encode() if body is not None else b"",
                                   capture_output=True,timeout=20)
                if hold:
                    require(out.returncode==1 and not out.stdout and out.stderr==hold)
                    return None
                require(out.returncode==0 and not out.stderr)
                return load(out.stdout)
            req=sample["request"]
            for path,source in req["files"].items():
                write(path,source)
            write("README.md","base\n")
            write("notes.txt","base\n")
            git("init","-q","-b","main","--object-format="+object_format)
            git("add",".")
            git("commit","-qm","independent reviewed Gradle artifacts")
            base=git("rev-parse","HEAD")
            body=dict(req,revision=base)
            for path in req["files"]:
                write(path,"dirty reviewed artifact input\n")
            write("README.md","dirty readme\n")
            write("notes.txt","staged note\n")
            git("add","notes.txt")
            status,index=git("status","--porcelain"),git("write-tree")
            branch=["branch-gradle",req["group"]["name"],base]
            first=native(branch,body)
            commit=first["commit"]
            tree=git("rev-parse",commit+"^{tree}")
            require(first["created"] is True and first["branch"]==f"renovo/{base}/{tree}")
            require(git("rev-parse",commit+"^")==base and set(git("diff","--name-only",base,commit).splitlines())=={CATALOG,XML})
            for path,source in sample["expected"].items():
                require(git_bytes("show",f"{commit}:{path}")==source.encode())
            stage=["stage-check-gradle",req["group"]["name"],base,tree,commit]
            recover=["restore-gradle",req["group"]["name"],base,tree,commit]
            observation=dict(files=2,tree=tree,commit=commit,revision=base,reviewed_only=True,remote_stage=False)
            refs=git("show-ref")
            require(native(stage,body)==observation and git("show-ref")==refs)
            native(["stage-check",base,tree,commit],hold=b"renovo: remote state differs from approval\n")
            native(recover,body,hold=b"renovo: Gradle verification restoration failed\n")
            require(native(["withdraw-local",base,tree,commit])==dict(restored=False,commit=commit))
            native(["restore-local",base,tree,commit],hold=b"renovo: Gradle dependency artifact verification required\n")
            native(stage,body,hold=b"renovo: Gradle reviewed local stage check failed\n")
            native(branch,body,hold=b"renovo: Gradle verification publication failed\n")
            require(native(recover,body)==dict(restored=True,commit=commit))
            require(native(stage,body)==observation)
            native(["stage-check",base,tree,commit],hold=b"renovo: remote state differs from approval\n")
            require(native(branch,body)==dict(first,created=False))
            native(recover,body,hold=b"renovo: Gradle verification restoration failed\n")
            require(git("rev-parse","HEAD")==base and git("status","--porcelain")==status
                    and git("write-tree")==index)
    return dict(local_exact_pairs=2,reviewed_stage_checks=2,withdrawn_reviewed_stage_holds=2,
                reviewed_local_restores=2,restored_reviewed_stage_checks=2,restored_generic_stage_holds=2,
                generic_stage_holds=2,generic_restore_holds=2,withdrawn_republish_holds=2,
                restored_commit_retries=2,live_restore_holds=4)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--root", type=Path, help="pinned Renovate source checkout")
    parser.add_argument("--reviewed-local",action="store_true",help="also compare exact typed local Gradle candidate inspection and recovery")
    args = parser.parse_args()
    try:
        ref = load(REFERENCE.read_bytes())
        report = replay(args.binary.resolve(strict=True), ref)
        if args.reviewed_local:
            report.update(reviewed_local(args.binary.resolve(strict=True)))
        if args.root:
            require(capture(args.root) == ref)
        print(json.dumps(dict(report, pinned_source_checked=bool(args.root))))
    except (ValueError, KeyError, OSError, TypeError, ElementTree.ParseError, zipfile.BadZipFile, subprocess.SubprocessError):
        sys.exit("Gradle comparison failed")


if __name__ == "__main__":
    main()
