"""Check registry source identities, provider bindings and HCL roles offline."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from compare import REVISION, load, require, unique
from groups_oracle import verify

TF = """terraform {
  required_providers {
    cloud = {
      source = "hashicorp/aws"
      version = "1.0.0"
    }
    random = {
      source = "hashicorp/random"
      version = "2.0.0"
    }
  }
}
module "sample" {
  source = "example/network/aws"
  version = "3.0.0"
}
"""
QUALIFIED = TF.replace("hashicorp/aws", "registry.terraform.io/hashicorp/aws")
SUBDIRECTORY = TF.replace("example/network/aws", "example/network/aws//modules/peering/v2")
CLI = TF.replace("terraform {", 'terraform {\n  required_version = "1.8.1" # Terraform CLI', 1)
SOURCES = (TF, QUALIFIED, SUBDIRECTORY, CLI)
LEGACY = tuple(TF.replace("hashicorp/aws", prefix + "terraform-providers/aws")
               for prefix in ("", "registry.terraform.io/"))
LOCK_PATH = "service/.terraform.lock.hcl"
LOCK = """provider "registry.terraform.io/hashicorp/aws" {
  version = "1.0.0"
}
"""
SCOPES = (("service/main.tf", "1.0.0"), ("service/app/main.tf", "1.0.0"), ("service-app/main.tf", None))
POLICY = dict(enabledManagers=['terraform'], groupSingleUpdates=True, packageRules=[
    dict(matchManagers=["terraform"], matchDepTypes=["module", "required_provider", "required_version"], groupName="tf {{depType}}"),
    dict(matchDepNames=["cloud"], matchPackageNames=["hashicorp/aws"], groupName="{{depName}} {{depType}}"),
])
PROBE = """
import {readFileSync} from 'node:fs';
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {extractPackageFile} from './lib/modules/manager/terraform/extract.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {api as hashicorp} from './lib/modules/versioning/hashicorp/index.ts';
import {compile} from './lib/util/template/index.ts';
await init();
GlobalConfig.set({localDir:process.env.HOME});
const {sources,legacy,scopes,packageRules}=JSON.parse(readFileSync(0,'utf8'));
const results=[];
for (const [index,source] of sources.entries()) {
 const {deps}=await extractPackageFile(source,'main.tf',{});
 const rows=[];
 for(const dep of deps) {
  normalizeDepNames(dep);
  if(index===1 && dep.depName==='cloud' &&
     (dep.registryUrls?.length!==1 || dep.registryUrls[0]!=='https://registry.terraform.io'))throw Error();
  if(dep.depType==='required_version') {
   const next=hashicorp.getNewValue({currentValue:dep.currentValue,newVersion:'1.8.2',rangeStrategy:'replace'});
   if(dep.versioning!=='hashicorp' || next!=='1.8.2')throw Error();
  }
  const p=await applyPackageRules({...dep,manager:'terraform',packageFile:'main.tf',packageRules});
  rows.push([dep.depType,dep.datasource,dep.depName,dep.packageName,dep.currentValue,dep.skipReason,compile(p.groupName,p)]);
 }
 results.push(rows);
}
for(const source of legacy){
 const {deps}=await extractPackageFile(source,'main.tf',{});
 const cloud=deps.filter(d=>d.depName==='cloud');
 if(cloud.length!==1 || cloud[0].packageName!=='hashicorp/cloud'
    || cloud[0].datasource!=='terraform-provider' || cloud[0].currentValue!=='1.0.0'
    || cloud[0].registryUrls?.length!==1 || cloud[0].registryUrls[0]!=='https://releases.hashicorp.com')throw Error();
}
for(const [file,expected] of scopes){
 const {deps}=await extractPackageFile(sources[0],file,{});
 const cloud=deps.filter(d=>d.depName==='cloud');
 if(cloud.length!==1 || cloud[0].packageName!=='hashicorp/aws'
    || (cloud[0].lockedVersion??null)!==expected
    || deps.some(d=>d.depName!=='cloud' && d.lockedVersion))throw Error();
}
console.log(JSON.stringify({results}));
"""


def reference(root, mark):
    mark(1)
    verify(root)
    mark(2)
    with TemporaryDirectory() as home:
        lock = Path(home) / LOCK_PATH
        lock.parent.mkdir()
        lock.write_text(LOCK)
        payload = dict(sources=SOURCES, legacy=LEGACY, scopes=SCOPES, packageRules=POLICY["packageRules"])
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             "--input-type=module", "-e", PROBE], cwd=root,
            input=json.dumps(payload).encode(),
            env={"PATH": os.environ["PATH"], "HOME": home,
                 "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            capture_output=True, check=True, timeout=300,
        )
    mark(3)
    return decode(result.stdout)


def decode(data):
    envelope = load(data)
    require(set(envelope) == {"results"} and isinstance(envelope["results"], list))
    bare, qualified, subdirectory, cli = envelope["results"]
    require(all(isinstance(rows, list) for rows in envelope["results"]))
    require(sorted(bare) == sorted(qualified) == sorted(subdirectory))
    require(sorted(cli) == sorted([*bare, CLI_ROW]))
    require(sorted(bare) == EXPECTED)
    return sorted(bare)


CLI_ROW = ["required_version", "github-releases", "hashicorp/terraform", "hashicorp/terraform",
           "1.8.1", None, "tf required_version"]
EXPECTED = [
    ["module", "terraform-module", "example/network/aws", "example/network/aws", "3.0.0", None, "tf module"],
    ["required_provider", "terraform-provider", "cloud", "hashicorp/aws", "1.0.0", None, "cloud required_provider"],
    ["required_provider", "terraform-provider", "random", "hashicorp/random", "2.0.0", None, "tf required_provider"],
]


def compare(rows, binary, manifest, mark):
    require(rows == EXPECTED)
    if manifest == CLI:
        rows = [*rows, CLI_ROW]
    targets = {"1.8.1": "1.8.2", "1.0.0": "1.1.0", "2.0.0": "2.1.0", "3.0.0": "3.1.0"}
    releases = {row[1] + ":" + row[3]: [targets[row[4]]] for row in rows}
    inputs = dict(files={"main.tf": manifest}, releases=releases, config=json.dumps(POLICY))

    def invoke(*args):
        result = subprocess.run([binary, *args], input=json.dumps(inputs).encode(), env={},
                                check=True, timeout=30, capture_output=True)
        require(not result.stderr)
        return load(result.stdout)

    mark(4)
    report = invoke("plan")
    mark(5)
    require(report["dependencies"] == len(rows) and not report["warnings"])
    expected = {row[-1]: row for row in rows}
    final = manifest
    for group in report["groups"]:
        mark(5)
        name = group["name"]
        require(group["display_group_name"] == name)
        _, source, _, package, old, _, _ = expected.pop(name)
        job, = group["jobs"]
        update, = job["updates"]
        require(job["manager"] == "terraform" and update["dep"]["name"] == package)
        require(update["dep"]["datasource"] == source and update["next"] == targets[old])
        mark(6)
        require(invoke("patch", name) == {"main.tf": manifest.replace(old, targets[old])})
        final = final.replace(old, targets[old])
    mark(7)
    require(not expected)
    inputs["files"] = {"main.tf": final}
    again = invoke("plan")
    require(again["dependencies"] == len(rows) and not again["warnings"] and not again["groups"])


def controls(binary, case):
    def run(inputs, *args):
        return subprocess.run([binary, *args], input=json.dumps(inputs).encode(), env={},
                              timeout=30, capture_output=True)

    if case < len(LEGACY):
        inputs = dict(files={"main.tf": LEGACY[case]}, releases={}, config=json.dumps(POLICY))
        result = run(inputs, "extract")
        require(result.returncode == 0 and not result.stderr)
        deps = json.loads(result.stdout, object_pairs_hook=unique)
        require(isinstance(deps, list) and len(deps) == 2)
        require(sorted((d["datasource"], d["name"], d["current"]) for d in deps) ==
                sorted((r[1], r[3], r[4]) for r in EXPECTED if r[2] != "cloud"))
        return

    path, owner = SCOPES[case - len(LEGACY)]
    files = {path: CLI, LOCK_PATH: LOCK}
    releases = {row[1] + ":" + row[3]: [row[4]] for row in [*EXPECTED, CLI_ROW]}
    inputs = dict(files=files, releases=releases, config=json.dumps(POLICY))
    provider = "terraform-provider:hashicorp/aws"
    releases[provider] = ["1.1.0"]
    result = run(inputs, "patch", "cloud required_provider")
    if owner:
        require(result.returncode == 1 and not result.stdout
                and result.stderr.strip() == b"renovo: Terraform provider lock verification required")
    else:
        require(result.returncode == 0 and not result.stderr
                and load(result.stdout) == {path: CLI.replace("1.0.0", "1.1.0")})
    releases[provider] = ["1.0.0"]
    releases["github-releases:hashicorp/terraform"] = ["1.8.2"]
    result = run(inputs, "patch", "tf required_version")
    require(result.returncode == 0 and not result.stderr
            and load(result.stdout) == {path: CLI.replace("1.8.1", "1.8.2")})


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    phase = case = 0

    def mark(code):
        nonlocal phase
        phase = code

    try:
        rows = reference(args.root, mark)
        for case, manifest in enumerate(SOURCES, 1):
            mark(4)
            compare(rows, args.binary.resolve(strict=True), manifest, mark)
        for index in range(len(LEGACY) + len(SCOPES)):
            case = index + 1
            mark(8 if index < len(LEGACY) else 9)
            controls(args.binary.resolve(strict=True), index)
        print(json.dumps(dict(revision=REVISION, declarations=13, groups=13, edits=13,
                              held_namespaces=len(LEGACY), lock_scopes=len(SCOPES))))
    except (OSError, ValueError, KeyError, TypeError, IndexError, subprocess.SubprocessError):
        # Only internal phase and fixture numbers may enter public CI logs.
        print(f"terraform_types_oracle.py: phase {phase} case {case}")
        sys.exit(1)


if __name__ == "__main__":
    main()
