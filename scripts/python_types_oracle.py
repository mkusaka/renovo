"""Compare static Python dependency groups with three pinned TOML managers."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from groups_oracle import verify

FILES={
 "pep/pyproject.toml":'''[project]
name="demo"
dependencies=["requests==1.0.0"]
[project.optional-dependencies]
extra=["click==1.0.1"]
[dependency-groups]
qa=["pytest==1.0.2"]
''',
 "legacy/pyproject.toml":'''[tool.poetry]
name="demo"
[tool.poetry.dependencies]
httpx="1.0.3"
web={version="1.0.7",optional=true}
[tool.poetry.dev-dependencies]
ruff={version="1.0.4",optional=true}
[tool.poetry.group.qa-tools.dependencies]
safety={version="1.0.8",optional=true}
[tool.poetry.group."Docs".dependencies]
mkdocs="1.0.9"
''',
 "Pipfile":'''[packages]
flask="==1.0.5"
[dev-packages]
black={version="==1.0.6"}
''',
}
POLICY = dict(groupSingleUpdates=True, packageRules=[
    dict(matchDepTypes=[
        "project.dependencies", "project.optional-dependencies", "dependency-groups",
        "dependencies", "dev-dependencies", "packages", "dev-packages", "extras", "qa-tools", "Docs"
    ], groupName="py {{depType}}"),
    dict(matchJsonata=[
        "manager = 'pep621' and depType = 'project.dependencies' and packageName = 'requests'",
        "datasource = 'pypi' and depName = 'httpx' and depType = 'dependencies'",
        'packageFile = "Pipfile" and packageName = "flask" and depType = "packages"'
    ], groupName="runtime"),
    dict(matchJsonata=["manager = 'poetry' and packageName = 'requests'"], groupName="unreachable"),
])
PROBE="""
import {readFileSync} from 'node:fs';
import {GlobalConfig} from './lib/config/global.ts';
import {extractPackageFile as pep621} from './lib/modules/manager/pep621/extract.ts';
import {extractPackageFile as poetry} from './lib/modules/manager/poetry/extract.ts';
import {extractPackageFile as pipenv} from './lib/modules/manager/pipenv/extract.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {compile} from './lib/util/template/index.ts';
GlobalConfig.set({localDir:process.env.HOME});
const {files,packageRules}=JSON.parse(readFileSync(0,'utf8'));
const rows=[];
for (const [packageFile,source] of Object.entries(files)) {
 const manager=packageFile==='Pipfile'?'pipenv':packageFile.startsWith('legacy/')?'poetry':'pep621';
 const {deps}=await ({pep621,poetry,pipenv}[manager])(source,packageFile,{});
 for(const dep of deps) {
   normalizeDepNames(dep);
   const p=await applyPackageRules({...dep,manager,packageFile,packageRules});
   rows.push([packageFile,manager,dep.datasource,dep.depName,dep.packageName,dep.currentValue,dep.skipReason,dep.depType,compile(p.groupName,p)]);
 }
}
console.log(JSON.stringify({rows}));
"""


def reference(root):
    verify(root)
    with TemporaryDirectory() as home:
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             "--input-type=module", "-e", PROBE], cwd=root,
            input=json.dumps(dict(files=FILES, packageRules=POLICY["packageRules"])).encode(),
            env={"PATH": os.environ["PATH"], "HOME": home,
                 "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            capture_output=True, check=True, timeout=300,
        )
    return sorted(load(result.stdout)["rows"])


def compare(rows, binary):
    expected = {}
    for index, (package, role) in enumerate(zip(
        ["requests", "click", "pytest", "httpx", "ruff", "flask", "black", "web", "safety", "mkdocs"],
        POLICY["packageRules"][0]["matchDepTypes"], strict=True
    )):
        file, manager = (("pep/pyproject.toml", "pep621") if index < 3 else
                         ("legacy/pyproject.toml", "poetry") if index in (3, 4, 7, 8, 9) else ("Pipfile", "pipenv"))
        value = ("" if manager == "poetry" else "==") + f"1.0.{index}"
        name = "runtime" if index in (0, 3, 5) else "py " + role
        expected[package] = [file, manager, "pypi", package, package, value, None, role, name]
    require(rows == sorted(expected.values()))
    releases = {"pypi:" + row[4]: ["1.1.0"] for row in rows}
    inputs = dict(files=FILES, releases=releases, config=json.dumps(POLICY))

    def invoke(*args):
        result = subprocess.run([binary, *args], input=json.dumps(inputs).encode(), env={},
                                check=True, timeout=30, capture_output=True)
        require(not result.stderr)
        return load(result.stdout)

    report = invoke("plan")
    require(report["dependencies"] == len(rows) and not report["warnings"])
    final = dict(FILES)
    require(len(report["groups"]) == 8)
    for group in report["groups"]:
        name = group["name"]
        require(group["display_group_name"] == name)
        patches = {}
        require(len(group["jobs"]) == (3 if name == "runtime" else 1))
        for job in group["jobs"]:
            update, = job["updates"]
            dep = update["dep"]
            file, manager, source, _, package, value, _, _, label = expected.pop(dep["name"])
            old = value.removeprefix("==")
            require(name == label and job["manager"] == manager and update["next"] == "1.1.0")
            require((dep["file"], dep["name"], dep["current"], dep["datasource"]) == (file, package, old, source))
            patches[file] = FILES[file].replace(old, "1.1.0")
            final[file] = final[file].replace(old, "1.1.0")
        require(invoke("patch", name) == patches)
    require(not expected)
    inputs["files"] = final
    again = invoke("plan")
    require(again["dependencies"] == len(rows) and not again["warnings"] and not again["groups"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        compare(reference(args.root), args.binary.resolve(strict=True))
        print(json.dumps(dict(revision=REVISION, declarations=10, groups=8, edits=10)))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Python declaration comparison failed")
