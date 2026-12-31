"""Prepare/classify the fixed ordinary Gradle file-only Maven fixture.

No download, Gradle process, installation, or source project operation.
Default mode verifies static fixture bytes only. Preparation writes a new
explicit scratch directory; actual solver is a separately approved gate.
"""
import argparse
import base64
import hashlib
import io
import json
from pathlib import Path
import xml.etree.ElementTree as ET
import zipfile

ROOT=Path(__file__).resolve().parents[1]
FIXTURE=ROOT/"tests/support/gradle_verification.json"
FIXTURE_SHA="a08f1c073f3e58af2c88369cc70dfb5d6330e9b3f1570f91f79a673c90e72f01"
CATALOG="gradle/libs.versions.toml"
XML="gradle/verification-metadata.xml"
SETTINGS="""rootProject.name = 'renovo-file-maven-fixture'
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        maven {
            url = uri(new File(settingsDir, '../mirror'))
            metadataSources {
                mavenPom()
                artifact()
            }
        }
    }
}
"""
BUILD="""configurations {
    reviewed {
        canBeResolved = true
        canBeConsumed = false
    }
}
dependencies {
    reviewed(libs.alpha)
    reviewed(libs.widget)
}
// Optional explicit file inventory is distinct from upstream dependencies.
// It reads only inert artifact bytes; it never loads artifact classes.
tasks.register('reviewedArtifactInventory') {
    doLast {
        configurations.reviewed.files.sort { it.name }.each { artifact ->
            def hash = java.security.MessageDigest.getInstance('SHA-256').digest(artifact.bytes).encodeHex()
            println("Renovo fixed artifact: ${artifact.name} ${hash}")
        }
    }
}
"""


def require(condition):
    if not condition:
        raise ValueError("unsupported fixed Gradle fixture shape")


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def parse_xml(raw):
    require(len(raw)<=256*1024 and b"<!DOCTYPE" not in raw and b"<!ENTITY" not in raw)
    root=ET.fromstring(raw)
    require(root.tag.endswith("verification-metadata"))
    config=root.find("{*}configuration")
    require(config is not None)
    flags={k:config.findtext("{*}"+k) for k in ("verify-metadata","verify-signatures")}
    rows={}
    for node in root.findall(".//{*}component"):
        identity=tuple(node.attrib.get(k) for k in ("group","name","version"))
        require(all(type(x) is str and x for x in identity) and identity not in rows)
        artifacts={}
        for artifact in node.findall("{*}artifact"):
            name=artifact.attrib.get("name")
            require(type(name) is str and name not in artifacts)
            artifacts[name]=[(x.tag.rsplit("}",1)[-1],dict(x.attrib)) for x in artifact]
        rows[identity]=artifacts
    return dict(flags=flags,schema=root.attrib,rows=rows)


def load_fixture():
    raw=FIXTURE.read_bytes()
    require(sha(raw)==FIXTURE_SHA)
    sample=json.loads(raw);request=sample["request"];expected=sample["expected"]
    require(set(request["files"])==set(expected)=={CATALOG,XML})
    require([row["package"] for row in request["trusted"]]==["org.example:alpha","org.example:widget"])
    mirror={};receipts={}
    for pair in request["trusted"]:
        group,name=pair["package"].split(":")
        require(group=="org.example" and name in ("alpha","widget"))
        for side,version in (("old","1.0.0"),("new","1.1.0")):
            selected=pair[side];require(len(selected)==2)
            for item,extension in zip(selected,("jar","pom"),strict=True):
                filename=f"{name}-{version}.{extension}"
                require(item["filename"]==filename)
                blob=base64.b64decode(item["data_base64"],validate=True)
                require(0<len(blob)<=4096 and sha(blob)==item["sha256"])
                if extension=="jar":
                    with zipfile.ZipFile(io.BytesIO(blob)) as archive:
                        require(archive.namelist()==["META-INF/MANIFEST.MF"])
                        require(f"Implementation-Version: {version}\r\n".encode() in archive.read(archive.namelist()[0]))
                else:
                    pom=ET.fromstring(blob)
                    require([pom.findtext("{*}"+tag) for tag in ("groupId","artifactId","version")]
                            ==[group,name,version] and not pom.findall(".//{*}dependency"))
                path=f"org/example/{name}/{version}/{filename}"
                require(path not in mirror);mirror[path]=blob
                receipts[side,filename]=item["sha256"]
    require(len(mirror)==8)
    for source,side in ((request["files"],"old"),(expected,"new")):
        parsed=parse_xml(source[XML].encode())
        require(parsed["flags"]=={"verify-metadata":"true","verify-signatures":"false"})
        version="1.0.0" if side=="old" else "1.1.0"
        for name in ("alpha","widget"):
            artifacts=parsed["rows"][("org.example",name,version)]
            for ext in ("jar","pom"):
                filename=f"{name}-{version}.{ext}"
                require(any(kind=="sha256" and value.get("value")==receipts[side,filename]
                            for kind,value in artifacts[filename]))
    return request["files"],expected,mirror,receipts


def prepare(output,original,candidate,mirror):
    output.mkdir(mode=0o700,parents=False,exist_ok=False)
    project=output/"project";project.mkdir()
    for path,body in {"settings.gradle":SETTINGS,"build.gradle":BUILD,**original}.items():
        file=project/path;file.parent.mkdir(parents=True,exist_ok=True)
        with file.open("xb") as f: f.write(body.encode())
    for path,raw in mirror.items():
        file=output/"mirror"/path;file.parent.mkdir(parents=True,exist_ok=True)
        with file.open("xb") as f: f.write(raw)
    candidate_dir=output/"expected-native";candidate_dir.mkdir()
    for path,text in candidate.items():
        file=candidate_dir/path;file.parent.mkdir(parents=True,exist_ok=True)
        with file.open("xb") as f: f.write(text.encode())
    return {"prepared":True,"project_files":4,"mirror_files":8,"expected_native_files":2,
            "source_only":True,"runtime_executed":False}


def classify(actual,expected,receipts,side):
    raw=actual.read_bytes();result=parse_xml(raw);wanted=parse_xml(expected[XML].encode())
    ver="1.0.0" if side=="old" else "1.1.0"
    matched=[];missing=[]
    for name in ("alpha","widget"):
        artifacts=result["rows"].get(("org.example",name,ver),{})
        for ext in ("jar","pom"):
            filename=f"{name}-{ver}.{ext}"
            target=matched if any(kind=="sha256" and row.get("value")==receipts[side,filename]
                                   for kind,row in artifacts.get(filename,[])) else missing
            target.append(filename)
    same_flags=result["flags"]==wanted["flags"]
    retained=("org.example","other","1.0.0")
    same_retained=result["rows"].get(retained)==wanted["rows"].get(retained)
    retained_previous=sorted(":".join(row) for row in result["rows"] if row[0:2] in
                             (("org.example","alpha"),("org.example","widget")) and row[2]!=ver)
    # Never normalize actual output or equate semantic selected hashes
    # with an exact supported native byte-for-byte artifact.
    return {"actual_sha256":sha(raw),"expected_sha256":sha(expected[XML].encode()),
            "exact_native_xml_bytes":raw==expected[XML].encode(),"selected_hash_rows_matched":sorted(matched),
            "selected_hash_rows_missing":sorted(missing),"verification_flags_unchanged":same_flags,
            "unrelated_retained_row_exact":same_retained,"previous_selected_versions_retained":retained_previous,
            "actual_schema_attributes":result["schema"],"expected_schema_attributes":wanted["schema"],
            "actual_component_roster":sorted(":".join(x) for x in result["rows"]),
            "expected_component_roster":sorted(":".join(x) for x in wanted["rows"])}


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--prepare",type=Path,help="new explicit scratch directory; no solver")
    parser.add_argument("--classify-old",type=Path,help="actual generated old verification XML")
    parser.add_argument("--classify-new",type=Path,help="actual generated new verification XML")
    args=parser.parse_args()
    original,candidate,mirror,receipts=load_fixture()
    result=dict(fixture_sha256=FIXTURE_SHA,verified_inert_artifacts=len(mirror),
                settings_sha256=sha(SETTINGS.encode()),build_sha256=sha(BUILD.encode()),
                source_only=True,runtime_executed=False)
    if args.prepare:
        result.update(prepare(args.prepare,original,candidate,mirror))
    if args.classify_old:
        result["old"]=classify(args.classify_old,original,receipts,"old")
    if args.classify_new:
        result["new"]=classify(args.classify_new,candidate,receipts,"new")
    print(json.dumps(result,sort_keys=True,indent=2))


if __name__=="__main__":
    main()
