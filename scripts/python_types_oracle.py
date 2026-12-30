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
        "manager in ['pipenv', 'pep621'] and depType in ['project.dependencies', 'packages'] and packageName = 'requests' or "
        "datasource = 'pypi' and depName = 'httpx' and depType = 'dependencies'",
        'packageFile = "Pipfile" and packageName = "flask" and depType = "packages"'
    ], groupName="runtime"),
    dict(matchJsonata=["manager = 'poetry' and packageName = 'requests'"], groupName="unreachable"),
])
NOW = 1_700_000_000
PINS = {
    "pyproject.toml": "[project]\nname='demo'\ndependencies=['demo-name[docs]==1.0.0','Mixed_Name==1.0.1']\n",
    "Pipfile": "[packages]\ndemo-name='==1.0.0'\nMixed_Name='==1.0.1'\n",
    "requirements.txt": "demo-name==1.0.0\nMixed_Name==1.0.1\n",
}
CURRENT = dict(matchCurrentAge=">= 1 day", groupName="old")
PROBE="""
import {mock} from 'node:test';
import {api} from './lib/modules/versioning/pep440/index.ts';
import {extractPackageFile as pip_requirements} from './lib/modules/manager/pip_requirements/extract.ts';
import {readFileSync} from 'node:fs';
import {GlobalConfig} from './lib/config/global.ts';
import {extractPackageFile as pep621} from './lib/modules/manager/pep621/extract.ts';
import {extractPackageFile as poetry} from './lib/modules/manager/poetry/extract.ts';
import {extractPackageFile as pipenv} from './lib/modules/manager/pipenv/extract.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {compile} from './lib/util/template/index.ts';
GlobalConfig.set({localDir:process.env.HOME});
const {files,packageRules,pinFiles,now,current}=JSON.parse(readFileSync(0,'utf8'));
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
mock.timers.enable({apis:['Date'],now:now*1000});
const pins=[];
for (const [packageFile,source] of Object.entries(pinFiles)) {
 const manager=packageFile==='Pipfile'?'pipenv':packageFile==='requirements.txt'?'pip_requirements':'pep621';
 const {deps}=await ({pep621,pip_requirements,pipenv}[manager])(source,packageFile,{});
 for(const dep of deps) {
   normalizeDepNames(dep);
   if (dep.skipReason || !api.isSingleVersion(dep.currentValue) || !api.isStable(dep.currentVersion)) throw Error();
   const currentVersionTimestamp=new Date((now-86400)*1000).toISOString();
   const p=await applyPackageRules({...dep,manager,packageFile,currentVersionTimestamp,packageRules:[current]});
   pins.push([packageFile,manager,dep.datasource,dep.depName,dep.packageName,dep.currentVersion,p.groupName]);
 }
}
console.log(JSON.stringify({rows,pins}));
"""


def reference(root):
    verify(root)
    with TemporaryDirectory() as home:
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             "--input-type=module", "-e", PROBE], cwd=root,
            input=json.dumps(dict(files=FILES, packageRules=POLICY["packageRules"], pinFiles=PINS,
                                  now=NOW, current=CURRENT)).encode(),
            env={"PATH": os.environ["PATH"], "HOME": home,
                 "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            capture_output=True, check=True, timeout=300,
        )
    data = load(result.stdout)
    return sorted(data["rows"]), sorted(data["pins"])


def compare_pins(pins, binary):
    expected = []
    for file, manager in [("Pipfile", "pipenv"), ("pyproject.toml", "pep621"),
                          ("requirements.txt", "pip_requirements")]:
        expected.append([file, manager, "pypi", "demo-name", "demo-name", "1.0.0", "old"])
        expected.append([file, manager, "pypi", "Mixed_Name", "mixed-name", "1.0.1", "old"])
    require(pins == sorted(expected))
    for file, manager, source, dep, package, version, label in pins:
        unsupported = dep != package
        text = {
            "pipenv": f"[packages]\n{dep}='=={version}'\n",
            "pep621": f"[project]\nname='demo'\ndependencies=['{dep}[docs]=={version}']\n",
            "pip_requirements": f"{dep}=={version}\n",
        }[manager]
        key = source + ":" + package
        inputs = dict(files={file: text}, releases={key: ["1.1.0"]},
                      config=json.dumps(dict(packageRules=[CURRENT])),
                      time=dict(now=NOW, published={key: {version: NOW - 86400}}))
        result = subprocess.run([binary, "plan"], input=json.dumps(inputs).encode(), env={},
                                timeout=30, capture_output=True)
        if unsupported:
            require(result.returncode > 0 and not result.stdout)
            continue
        require(result.returncode == 0 and not result.stderr)
        report = load(result.stdout)
        require(report["dependencies"] == 1 and not report["warnings"])
        group, = report["groups"]
        job, = group["jobs"]
        require(group["name"] == label and job["manager"] == manager)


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
        rows, pins = reference(args.root)
        binary = args.binary.resolve(strict=True)
        compare(rows, binary)
        compare_pins(pins, binary)
        print(json.dumps(dict(revision=REVISION, declarations=10, groups=8, edits=10, current_pins=3, held=3)))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Python declaration comparison failed")
