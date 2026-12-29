"""Compare Composer and Deno JSON declaration roles against the pinned managers."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from groups_oracle import verify

FILES = {
    "composer.json": json.dumps({"require": {"example/core": "1.0.0", "example/app": "1.0.0"},
                                 "require-dev": {"example/test": "1.0.0", "example/skip": "1.0.0"}}),
    "deno.json": json.dumps({"imports": {"a": "npm:tool@1.0.0", "b": "jsr:@example/lib@1.0.0"}}),
}
POLICY = dict(groupSingleUpdates=True, packageRules=[
    dict(matchDepTypes=["require*"], groupName="php {{depType}}"),
    dict(matchDepTypes=["require-dev"], matchPackageNames=["example/skip"], enabled=False),
    dict(matchDepTypes=["imports"], groupName="deno {{depType}}"),
])
PROBE = """
import { readFileSync } from 'node:fs';
import { GlobalConfig } from './lib/config/global.ts';
import { extractPackageFile } from './lib/modules/manager/composer/extract.ts';
import { extractAllPackageFiles } from './lib/modules/manager/deno/extract.ts';
import { normalizeDepNames } from './lib/workers/repository/extract/manager-files.ts';
import { applyPackageRules } from './lib/util/package-rules/index.ts';
import { compile } from './lib/util/template/index.ts';
GlobalConfig.set({localDir:process.env.HOME});
const {files,policy} = JSON.parse(readFileSync(0,'utf8'));
const rows=[];
for (const manager of ['composer','deno']) {
  const packageFile=manager+'.json';
  const found = manager==='composer' ? await extractPackageFile(files[packageFile],packageFile) :
    (await extractAllPackageFiles({},[packageFile]))[0];
  for (const dep of found.deps) {
    normalizeDepNames(dep);
    if (dep.skipReason || dep.currentValue !== '1.0.0') throw Error('Unexpected declaration');
    const p=await applyPackageRules({...policy,...dep,manager,packageFile,enabled:true});
    rows.push([dep.datasource+':'+dep.packageName,dep.depType,p.enabled ? compile(p.groupName,p) : null]);
  }
}
console.log(JSON.stringify({rows}));
"""


def reference(root):
    verify(root)
    with TemporaryDirectory() as home:
        (Path(home) / "deno.json").write_text(FILES["deno.json"])
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             "--input-type=module", "-e", PROBE], cwd=root,
            input=json.dumps(dict(files=FILES, policy=POLICY)).encode(),
            env={"PATH": os.environ["PATH"], "HOME": home,
                 "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            capture_output=True, check=True, timeout=300,
        )
    return sorted(load(result.stdout)["rows"])


def compare(rows, binary):
    require(rows == [
        ["jsr:@example/lib", "imports", "deno imports"],
        ["npm:tool", "imports", "deno imports"],
        ["packagist:example/app", "require", "php require"],
        ["packagist:example/core", "require", "php require"],
        ["packagist:example/skip", "require-dev", None],
        ["packagist:example/test", "require-dev", "php require-dev"],
    ])
    expected = {}
    releases = {}
    for lookup, _, name in rows:
        if name is not None:
            releases[lookup] = ["1.1.0"]
            expected.setdefault(name, []).append(lookup)
    inputs = dict(files=FILES, releases=releases, config=json.dumps(POLICY))

    def invoke(*args):
        result = subprocess.run([binary, *args], input=json.dumps(inputs).encode(), env={},
                                check=True, capture_output=True, timeout=30)
        require(not result.stderr)
        return load(result.stdout)

    result = invoke("plan")
    require(not result["warnings"] and result["dependencies"] == len(rows))
    require(len(result["groups"]) == len(expected))
    edited = dict(FILES)
    for group in result["groups"]:
        name = group["name"]
        require(group["display_group_name"] == name)
        job, = group["jobs"]
        keys = sorted(u["dep"]["datasource"] + ":" + u["dep"]["name"] for u in job["updates"])
        require(keys == expected.pop(name))
        if name == "deno imports":
            file = "deno.json"
            edited[file] = FILES[file].replace("1.0.0", "1.1.0")
            patch = edited[file]
        else:
            file = "composer.json"
            patch = FILES[file]
            for key in keys:
                prefix = '"' + key.split(":", 1)[1] + '": "'
                patch = patch.replace(prefix + "1.0.0", prefix + "1.1.0")
                edited[file] = edited[file].replace(prefix + "1.0.0", prefix + "1.1.0")
        require(invoke("patch", name) == {file: patch})
    require(not expected)
    inputs["files"] = edited
    again = invoke("plan")
    require(again["dependencies"] == len(rows) and not again["groups"] and not again["warnings"])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        compare(reference(args.root), args.binary.resolve(strict=True))
        print(json.dumps(dict(revision=REVISION, declarations=6, groups=3, edits=5, disabled=1)))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("JSON declaration type comparison failed")
