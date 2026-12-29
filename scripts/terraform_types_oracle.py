"""Check registry source identities, provider bindings and HCL roles offline."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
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
POLICY = dict(groupSingleUpdates=True, packageRules=[
    dict(matchDepTypes=["module", "required_provider"], groupName="tf {{depType}}"),
    dict(matchDepNames=["cloud"], matchPackageNames=["hashicorp/aws"], groupName="{{depName}} {{depType}}"),
])
PROBE = """
import {readFileSync} from 'node:fs';
import {GlobalConfig} from './lib/config/global.ts';
import {extractPackageFile} from './lib/modules/manager/terraform/extract.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {compile} from './lib/util/template/index.ts';
GlobalConfig.set({localDir:process.env.HOME});
const {source,packageRules}=JSON.parse(readFileSync(0,'utf8'));
const {deps}=await extractPackageFile(source,'main.tf',{});
const rows=[];
for(const dep of deps) {
 normalizeDepNames(dep);
 const p=await applyPackageRules({...dep,manager:'terraform',packageFile:'main.tf',packageRules});
 rows.push([dep.depType,dep.datasource,dep.depName,dep.packageName,dep.currentValue,dep.skipReason,compile(p.groupName,p)]);
}
console.log(JSON.stringify({rows}));
"""


def reference(root):
    verify(root)
    with TemporaryDirectory() as home:
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             "--input-type=module", "-e", PROBE], cwd=root,
            input=json.dumps(dict(source=TF, packageRules=POLICY["packageRules"])).encode(),
            env={"PATH": os.environ["PATH"], "HOME": home,
                 "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            capture_output=True, check=True, timeout=300,
        )
    return sorted(load(result.stdout)["rows"])


EXPECTED = [
    ["module", "terraform-module", "example/network/aws", "example/network/aws", "3.0.0", None, "tf module"],
    ["required_provider", "terraform-provider", "cloud", "hashicorp/aws", "1.0.0", None, "cloud required_provider"],
    ["required_provider", "terraform-provider", "random", "hashicorp/random", "2.0.0", None, "tf required_provider"],
]


def compare(rows, binary):
    require(rows == EXPECTED)
    targets = {"1.0.0": "1.1.0", "2.0.0": "2.1.0", "3.0.0": "3.1.0"}
    releases = {row[1] + ":" + row[3]: [targets[row[4]]] for row in rows}
    inputs = dict(files={"main.tf": TF}, releases=releases, config=json.dumps(POLICY))

    def invoke(*args):
        result = subprocess.run([binary, *args], input=json.dumps(inputs).encode(), env={},
                                check=True, timeout=30, capture_output=True)
        require(not result.stderr)
        return load(result.stdout)

    report = invoke("plan")
    require(report["dependencies"] == 3 and not report["warnings"])
    expected = {row[-1]: row for row in rows}
    final = TF
    for group in report["groups"]:
        name = group["name"]
        require(group["display_group_name"] == name)
        _, source, _, package, old, _, _ = expected.pop(name)
        job, = group["jobs"]
        update, = job["updates"]
        require(job["manager"] == "terraform" and update["dep"]["name"] == package)
        require(update["dep"]["datasource"] == source and update["next"] == targets[old])
        require(invoke("patch", name) == {"main.tf": TF.replace(old, targets[old])})
        final = final.replace(old, targets[old])
    require(not expected)
    inputs["files"] = {"main.tf": final}
    again = invoke("plan")
    require(again["dependencies"] == 3 and not again["warnings"] and not again["groups"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        compare(reference(args.root), args.binary.resolve(strict=True))
        print(json.dumps(dict(revision=REVISION, declarations=3, groups=3, edits=3)))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Terraform declaration comparison failed")
