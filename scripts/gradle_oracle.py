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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--root", type=Path, help="pinned Renovate source checkout")
    args = parser.parse_args()
    try:
        ref = load(REFERENCE.read_bytes())
        report = replay(args.binary.resolve(strict=True), ref)
        if args.root:
            require(capture(args.root) == ref)
        print(json.dumps(dict(report, pinned_source_checked=bool(args.root))))
    except (ValueError, KeyError, OSError, TypeError, ElementTree.ParseError, zipfile.BadZipFile, subprocess.SubprocessError):
        sys.exit("Gradle comparison failed")


if __name__ == "__main__":
    main()
