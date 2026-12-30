"""Compare literal Maven and NuGet declaration roles with the pinned managers."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

import nuget_lock_oracle as locks
from compare import REVISION, load, require
from groups_oracle import verify


def dependency(name, version, extra="", tag="dependency"):
    return (f"<{tag}><groupId>example</groupId><artifactId>{name}</artifactId>"
            f"<version>{version}</version>{extra}</{tag}>")


SCOPES = ["compile", "provided", "runtime", "test", "system", "import", "optional"]
FILES = {
    "pom.xml": (
        "<project><modelVersion>4.0.0</modelVersion><dependencies>"
        + "".join(dependency(scope, f"1.0.{index}", extra) for index, (scope, extra) in enumerate(zip(
            SCOPES, ["", "<scope>provided</scope>", "<scope>runtime</scope>", "<scope>test</scope>",
                     "<scope>system</scope>", "<scope>import</scope>", "<scope>test</scope><optional>true</optional>"],
            strict=True)))
        + "</dependencies><build><plugins>"
        + dependency("plugin", "1.0.7", "<dependencies>" + dependency(
            "nested", "1.0.8", "<scope>test</scope>") + "</dependencies>", "plugin")
        + "</plugins></build></project>"
    ),
    "app.csproj": (
        '<Project><ItemGroup><PackageReference Include="Alpha"><Version>1.0.9</Version></PackageReference>'
        '<DotNetCliToolReference Include="Tool" version=" 1.0.11 " />'
        '<PackageReference Include="Lib" VersionOverride="1.0.12" />'
        '<PackageReference Update="Other"><VersionOverride> 1.0.13 </VersionOverride></PackageReference>'
        '</ItemGroup></Project>'
    ),
    "Directory.Packages.props": (
        '<Project><ItemGroup><PackageVersion Include="Beta" Version="1.0.10" />'
        '<GlobalPackageReference Include="Analyzers" Version="1.0.14" PrivateAssets="all" />'
        '</ItemGroup></Project>'
    ),
}
POLICY = dict(groupSingleUpdates=True, packageRules=[
    dict(matchDepTypes=SCOPES + ["build", "nuget"], groupName="xml {{depType}}"),
])
PROBE = """
import {readFileSync} from 'node:fs';
import {GlobalConfig} from './lib/config/global.ts';
import {extractPackage} from './lib/modules/manager/maven/extract.ts';
import {extractPackageFile} from './lib/modules/manager/nuget/extract.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {compile} from './lib/util/template/index.ts';
GlobalConfig.set({localDir:process.env.HOME});
const {files,packageRules,projects}=JSON.parse(readFileSync(0,'utf8'));
const rows=[];
for (const [packageFile,source] of Object.entries(files)) {
 const manager=packageFile==='pom.xml'?'maven':'nuget';
 const {deps}=await (manager==='maven'?extractPackage:extractPackageFile)(source, packageFile, {});
 for (const dep of deps) {
   const p=await applyPackageRules({...dep,manager,packageFile,packageRules});
   rows.push([packageFile,dep.datasource,dep.depName,dep.currentValue,dep.skipReason,dep.depType,compile(p.groupName,p)]);
 }
}
const lockRows=[];
for (const [path, source] of Object.entries(projects)) {
 const result = await extractPackageFile(source, path, {});
 lockRows.push([path,result.deps.map(d=>[d.datasource,d.depName,d.currentValue]),result.lockFiles ?? []]);
}
console.log(JSON.stringify({rows,lockRows}));
"""


def reference(root):
    verify(root)
    with TemporaryDirectory() as home:
        locks.stage(Path(home))
        projects = {path: locks.FILES[path] for path in locks.PROJECTS}
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             "--input-type=module", "-e", PROBE], cwd=root,
            input=json.dumps(dict(files=FILES, packageRules=POLICY["packageRules"], projects=projects)).encode(),
            env={"PATH": os.environ["PATH"], "HOME": home,
                 "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            capture_output=True, check=True, timeout=300,
        )
    result = load(result.stdout)
    locks.verify_rows(result["lockRows"])
    return sorted(result["rows"])


def compare(rows, binary):
    expected = [
        ["Directory.Packages.props", "nuget", "Beta", "1.0.10", None, "nuget", "xml nuget"],
        ["app.csproj", "nuget", "Alpha", "1.0.9", None, "nuget", "xml nuget"],
        ["app.csproj", "nuget", "Tool", "1.0.11", None, "nuget", "xml nuget"],
        ["app.csproj", "nuget", "Lib", "1.0.12", None, "nuget", "xml nuget"],
        ["app.csproj", "nuget", "Other", "1.0.13", None, "nuget", "xml nuget"],
        ["Directory.Packages.props", "nuget", "Analyzers", "1.0.14", None, "nuget", "xml nuget"],
    ]
    for index, name in enumerate(SCOPES + ["plugin", "nested"]):
        role = name if name in SCOPES else "build"
        expected.append(["pom.xml", "maven", "example:" + name, f"1.0.{index}", None, role, "xml " + role])
    require(rows == sorted(expected))
    releases = {row[1] + ":" + row[2]: ["1.1.0"] for row in rows}
    inputs = dict(files=FILES, releases=releases, config=json.dumps(POLICY))

    def invoke(*args):
        result = subprocess.run([binary, *args], input=json.dumps(inputs).encode(), env={},
                                check=True, timeout=30, capture_output=True)
        require(not result.stderr)
        return load(result.stdout)

    report = invoke("plan")
    require(report["dependencies"] == len(rows) and not report["warnings"])
    names = {row[-1] for row in rows}
    final = dict(FILES)
    for group in report["groups"]:
        name = group["name"]
        require(group["display_group_name"] == name and name in names)
        names.remove(name)
        patches = {}
        planned = []
        for job in group["jobs"]:
            for update in job["updates"]:
                dep = update["dep"]
                require(job["manager"] == dep["datasource"] and update["next"] == "1.1.0")
                planned.append([dep["file"], dep["datasource"], dep["name"], dep["current"]])
        matching = [row[:4] for row in rows if row[-1] == name]
        require(sorted(planned) == matching)
        for file, _, _, old in matching:
            patches[file] = patches.get(file, FILES[file]).replace(old, "1.1.0")
            final[file] = final[file].replace(old, "1.1.0")
        require(invoke("patch", name) == patches)
    require(not names)
    inputs["files"] = final
    again = invoke("plan")
    require(again["dependencies"] == len(rows) and not again["warnings"] and not again["groups"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        binary = args.binary.resolve(strict=True)
        compare(reference(args.root), binary)
        projects = locks.replay(binary)
        print(json.dumps(dict(revision=REVISION, declarations=15, groups=9, edits=15, lock_projects=projects)))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("XML declaration comparison failed")
