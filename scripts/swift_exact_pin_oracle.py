"""Compare actual pinned Swift exact extraction, edit and artifact byte updates.

Only inert synthetic manifests, local lock files and caller-supplied synthetic
revision receipts are used. The SCM path roster is stubbed; no SwiftPM, Git
resolution, remote registry, package code or production write is invoked.
"""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import load, require
from groups_oracle import verify

BASE = "a" * 40
BAD = b"renovo: invalid or unsupported Swift exact pin transaction\n"
CAPTURE = Path(__file__).resolve().parents[1] / "tests/support/swift_exact_pins.json"
PROBE = r"""
import {readFileSync} from 'node:fs';
import {GlobalConfig} from './lib/config/global.ts';
import {LocalFs} from './lib/modules/platform/local/scm.ts';
import {setPlatformScmApi} from './lib/modules/platform/scm.ts';
import {extractPackageFile} from './lib/modules/manager/swift/extract.ts';
import {updateArtifacts} from './lib/modules/manager/swift/artifacts.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {api} from './lib/modules/versioning/swift/index.ts';
const cases = JSON.parse(readFileSync(0,'utf8'));
const results=[];
let roster=[];
LocalFs.prototype.getFileList = async () => roster;
setPlatformScmApi('local');
for (const sample of cases) {
  GlobalConfig.set({localDir:sample.directory});
  roster=sample.request.tracked_paths;
  const filename=Object.keys(sample.request.files).find(p=>p.endsWith('Package.swift'));
  let source=sample.request.files[filename];
  const extracted=extractPackageFile(source).deps;
  const upgrades=[];
  for (const update of sample.request.group.updates) {
    const depIndex=extracted.findIndex(dep=>dep.depName===update.dep.name);
    if (depIndex<0) throw Error('missing extraction');
    const dep=extracted[depIndex];
    normalizeDepNames(dep);
    const receipt=sample.request.trusted.find(r=>r.package===dep.depName);
    if (!receipt || !receipt.new_revision) throw Error('missing synthetic digest');
    const declared=sample.declared.find(row=>row[0]===dep.depName)?.[1];
    const isRange=sample.name==='range-different-pin';
    if (api.isSingleVersion(dep.currentValue)===isRange || dep.currentValue!==declared
        || dep.datasource!==update.dep.datasource) throw Error('unexpected Swift dependency');
    const newValue=api.getNewValue({currentValue:dep.currentValue,newVersion:update.next});
    if (newValue!==(isRange?`from: "${update.next}"`:update.next)) throw Error('unexpected replacement');
    const upgrade={...dep,manager:'swift',packageFile:filename,depIndex,
                   currentVersion:update.dep.current,newVersion:update.next,
                   newValue,newDigest:receipt.new_revision,updateType:'minor'};
    const next=await doAutoReplace(upgrade,source,false);
    if (typeof next!=='string'||next===source) throw Error('no upstream exact edit');
    source=next;
    upgrades.push(upgrade);
  }
  const artifacts=await updateArtifacts({updatedDeps:upgrades,packageFileName:filename,
      newPackageFileContent:source,config:{}});
  const files={[filename]:source};
  for (const a of artifacts??[]) {
    if (!a.file || a.file.type!=='addition' || Object.hasOwn(files,a.file.path))
      throw Error('unexpected Swift artifact');
    files[a.file.path]=a.file.contents;
  }
  results.push({name:sample.name,files,declared:extracted.map(d=>[d.depName,d.currentValue])});
}
console.log(JSON.stringify(results));
"""


def sha(raw):
    return hashlib.sha256(raw.encode()).hexdigest()


def canonical(url):
    return url.removeprefix("https://github.com/").removesuffix(".git").lower()


def manifest(rows, *, crlf=False):
    lines = [
        "// swift-tools-version: 6.0", "import PackageDescription", "",
        "let package = Package(", '    name: "Fixture",', "    dependencies: [",
    ]
    for url, version, _ in rows:
        lines.append(f'        .package(url: "{url}", exact: "{version}"),')
    lines.extend(["    ]", ")", ""])
    return ("\r\n" if crlf else "\n").join(lines)


def lock(rows, version, style):
    pins = []
    for _, current, location in reversed(rows):
        identity = canonical(location).split("/")[-1]
        revision = ("1" if identity == "widget" else "2") * 40
        pins.append(dict(identity=identity, kind="remoteSourceControl", location=location,
                         state=dict(revision=revision, version=current)))
    value = {}
    if version == 3:
        value["originHash"] = "c" * 64
    value.update(pins=pins, version=version)
    if style == "compact":
        return json.dumps(value, separators=(",", ":")) + "\n"
    if style == "swiftpm":
        return json.dumps(value, indent=2, separators=(",", " : ")) + "\n"
    return json.dumps(value, indent=2) + "\n"


def fixture(name, *, root="", version=2, style="pretty", crlf=False, both=False,
            old_lock_version=None, extra_lock=False):
    rows = [
        ("https://github.com/Org/Widget.git", "1.2.3", "https://github.com/org/widget"),
        ("https://github.com/org/helper", "1.2.3", "https://github.com/ORG/helper.git"),
    ]
    source = manifest(rows, crlf=crlf)
    lock_rows = copy.deepcopy(rows)
    if old_lock_version:
        url, _, location = lock_rows[0]
        lock_rows[0] = (url, old_lock_version, location)
    raw_lock = lock(lock_rows, version, style)
    manifest_file = root + "Package.swift"
    lock_file = root + "Package.resolved"
    selected = rows if both else rows[:1]
    trusted, updates = [], []
    for index, (url, current, location) in enumerate(selected):
        package = url.removeprefix("https://github.com/").removesuffix(".git")
        next_version = ("2.3.4", "1.9.8")[index]
        receipt = dict(package=package, source="https://github.com/" + canonical(url),
                       old_version=current, new_version=next_version,
                       old_revision=str(index + 1) * 40, new_revision=str(index + 5) * 40)
        trusted.append(receipt)
        updates.append(dict(dep=dict(name=package, manager="swift", datasource="github-tags",
                                     current=current, file=manifest_file), next=next_version))
    before = {manifest_file: source, lock_file: raw_lock}
    paths = [manifest_file, lock_file, "README.md", ".github/workflows/check.yml"]
    if extra_lock:
        path = "Other.xcodeproj/project.xcworkspace/xcshareddata/swiftpm/Package.resolved"
        before[path] = raw_lock
        paths.append(path)
    # Build expected bytes independently from reviewed field values, not the
    # native verifier. The actual pinned artifact output is compared to these.
    after_rows = [(url, next((r["new_version"] for r in trusted
                             if r["source"] == "https://github.com/" + canonical(url)), current), loc)
                  for url, current, loc in rows]
    after_manifest = manifest(after_rows, crlf=crlf)
    after_lock = json.loads(raw_lock)
    for pin in after_lock["pins"]:
        for receipt in trusted:
            if "https://github.com/" + canonical(pin["location"]) == receipt["source"] and pin["state"]["version"] == receipt["old_version"]:
                pin["state"].update(revision=receipt["new_revision"], version=receipt["new_version"])
    kwargs = {"separators":(",",":")} if style == "compact" else (
        {"indent":2,"separators":(",", " : ")} if style == "swiftpm" else {"indent":2})
    after_lock = json.dumps(after_lock, **kwargs) + "\n"
    reference = {manifest_file: after_manifest}
    if after_lock != raw_lock:
        reference[lock_file] = after_lock
        if extra_lock:
            reference[paths[-1]] = after_lock
    expected = reference if not (old_lock_version or extra_lock) else None
    # For held stale/extra rosters the digest also describes an attempted
    # replacement, but the native scope rejects before accepting it.
    replacement = {manifest_file: after_manifest, lock_file: after_lock}
    request = dict(schema=1, revision=BASE, group=dict(name="weekly", updates=updates),
                   files=before, tracked_paths=paths, source_sha256={p:sha(v) for p,v in before.items()},
                   replacement_sha256={p:sha(v) for p,v in replacement.items()}, trusted=trusted)
    return dict(name=name, request=request, expected=expected, reference=reference,
                declared=[[url.removeprefix("https://github.com/").removesuffix(".git"), current]
                          for url,current,_ in rows])


def refresh(case, manifest_source, lock_source, manifest_result, lock_result):
    request=case["request"]
    request["files"]={"Package.swift":manifest_source,"Package.resolved":lock_source}
    request["source_sha256"]={p:sha(v) for p,v in request["files"].items()}
    case["reference"]={"Package.swift":manifest_result,"Package.resolved":lock_result}
    request["replacement_sha256"]={p:sha(v) for p,v in case["reference"].items()}
    case["expected"]=None
    return case


def range_fixture():
    case=fixture("range-different-pin",old_lock_version="1.2.2")
    before=case["request"]["files"]
    after=case["reference"]
    case["declared"][0][1]='from: "1.2.3"'
    return refresh(case,before["Package.swift"].replace('exact: "1.2.3"','from: "1.2.3"',1),
                   before["Package.resolved"],
                   after["Package.swift"].replace('exact: "2.3.4"','from: "2.3.4"',1),
                   before["Package.resolved"].replace('"1.2.2"','"2.3.4"',1).replace("1"*40,"5"*40,1))


def registry_fixture():
    case=fixture("registry-no-revision")
    before=case["request"]["files"]
    after=case["reference"]
    old='.package(url: "https://github.com/Org/Widget.git"'
    new='.package(id: "scope.widget"'
    lock_before=json.loads(before["Package.resolved"])
    lock_after=json.loads(after["Package.resolved"])
    for value in (lock_before,lock_after):
        pin=value["pins"][-1]
        pin.update(identity="scope.widget",kind="registry",location="scope.widget")
        del pin["state"]["revision"]
    item=case["request"]["group"]["updates"][0]["dep"]
    item.update(datasource="swift-package-registry",name="scope.widget")
    case["request"]["trusted"][0].update(package="scope.widget",source="https://registry.invalid")
    case["declared"][0][0]="scope.widget"
    return refresh(case,before["Package.swift"].replace(old,new),
                   json.dumps(lock_before,indent=2)+"\n",
                   after["Package.swift"].replace(old,new),
                   json.dumps(lock_after,indent=2)+"\n")


def cross_protocol_fixture():
    case=fixture("cross-protocol-lock")
    before=case["request"]["files"]
    after=case["reference"]
    old="https://github.com/org/widget"
    new="git@github.com:Org/Widget.git"
    return refresh(case,before["Package.swift"],before["Package.resolved"].replace(old,new),
                   after["Package.swift"],after["Package.resolved"].replace(old,new))


def fixtures():
    yield fixture("v2-one-of-two")
    yield fixture("v3-two-reviewed", root="app/", version=3, style="swiftpm", both=True)
    yield fixture("v2-compact-crlf", root="nested/app/", style="compact", crlf=True)
    yield fixture("v3-one-of-two", version=3, style="swiftpm")
    yield fixture("stale-exact-from", old_lock_version="1.2.2")
    yield fixture("multiple-tracked-locks", extra_lock=True)
    yield range_fixture()
    yield registry_fixture()
    yield cross_protocol_fixture()


def reference(root, cases):
    verify(root)
    with TemporaryDirectory() as scratch:
        payload = []
        for i, case in enumerate(cases):
            directory = Path(scratch) / str(i)
            directory.mkdir()
            for path, source in case["request"]["files"].items():
                dest = directory / path
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(source.encode())
            payload.append(dict(case, directory=str(directory)))
        run = subprocess.run(["node", "--permission", "--allow-fs-read=.",
                              "--allow-fs-read=" + scratch, "--allow-fs-write=" + scratch,
                              "--input-type=module", "-e", PROBE],
                             cwd=root, env={"PATH":os.environ["PATH"], "HOME":scratch,
                                            "RENOVATE_X_IGNORE_RE2":"true", "LOG_LEVEL":"fatal"},
                             input=json.dumps(payload).encode(), capture_output=True,
                             check=True, timeout=120)
        reports = json.loads(run.stdout)
        require(len(reports)==len(cases))
        for case, report in zip(cases,reports):
            require(report==dict(name=case["name"],files=case["reference"],declared=case["declared"]))
        return reports


def native(binary,cases):
    metrics = dict(byte_matches=0, held=0, empty_replans=0, ordinary_holds=0)
    with TemporaryDirectory() as root:
        def run(args, request):
            return subprocess.run([binary,*args], cwd=root, env={},
                                  input=json.dumps(request).encode(), capture_output=True, timeout=30)
        for case in cases:
            req=case["request"]
            result=run(["verify-swift-lock","weekly",BASE],req)
            if case["expected"] is None:
                require(result.returncode==1 and result.stderr==BAD and not result.stdout)
                metrics["held"]+=1
                continue
            require(result.returncode==0 and not result.stderr and load(result.stdout)==case["expected"])
            metrics["byte_matches"]+=1
            releases={f"github-tags:{name}":[current] for name,current in case["declared"]}
            releases.update({f'{u["dep"]["datasource"]}:{u["dep"]["name"]}':[u["next"]] for u in req["group"]["updates"]})
            snapshot=dict(config="{groupName:'weekly', separateMajorMinor:false}", releases=releases, files=req["files"])
            patch=run(["patch","weekly"],snapshot)
            require(patch.returncode==1 and not patch.stdout)
            metrics["ordinary_holds"]+=1
            snapshot["files"]=case["expected"]
            replan=run(["plan"],snapshot)
            require(replan.returncode==0 and not replan.stderr and not load(replan.stdout)["groups"])
            metrics["empty_replans"]+=1
        require(not list(Path(root).iterdir()))
    return metrics


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path,help="Prepared pinned Renovate source tree")
    parser.add_argument("--binary",type=Path)
    args=parser.parse_args()
    cases=list(fixtures())
    try:
        require(load(CAPTURE.read_bytes())=={"cases":cases})
        report={"reference":reference(args.root.resolve(strict=True),cases)}
        if args.binary:
            report["native"]=native(args.binary.resolve(strict=True),cases)
        print(json.dumps(report,sort_keys=True))
    except (OSError,KeyError,TypeError,ValueError,subprocess.SubprocessError):
        parser.exit(1,"Swift exact pin reference replay failed\n")


if __name__=="__main__":
    main()
