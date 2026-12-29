"""Compare exact registry declarations, aliases and ordered type rules in Cargo.toml."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from groups_oracle import verify

MANIFEST = """[dependencies]
core = "1.0.0"
[dev-dependencies]
tests = "1.0.0"
[build-dependencies]
local = { package = "compiler", version = "1.0.0" }
[workspace.dependencies]
shared = "1.0.0"
[target.'cfg(unix)'.dependencies]
runtime = "1.0.0"
[target.'cfg(unix)'.dev-dependencies]
checks = "1.0.0"
[target.'cfg(unix)'.build-dependencies]
generator = "1.0.0"
"""
POLICY = dict(extends=[":disableDevDependencies"], groupSingleUpdates=True, packageRules=[
    dict(matchDepTypes=["dependencies"], groupName="runtime"),
    dict(matchDepTypes=["build-dependencies"], groupName="build"),
    dict(matchDepTypes=["workspace.dependencies"], groupName="common"),
    dict(matchDepTypes=["build-dependencies"], matchPackageNames=["compiler"],
         matchDepNames=["local"], groupName="{{depName}} {{packageName}}"),
    dict(matchDepTypes=["dev-dependencies"], matchDepNames=["checks"], enabled=True, groupName="build"),
])

ALIASES = {
    "cargo": ("Cargo.toml", "crate", '[dependencies]\nlocal={package="library",version="1.0.0"}\n'),
    "npm": ("package.json", "npm", '{"dependencies":{"local":"npm:library@1.0.0"}}'),
}
EXCLUSIONS = [
    (dict(ignoreDeps=["local"]), True),
    (dict(ignoreDeps=["library"]), False),
    (dict(ignoreDeps=["LOCAL"]), False),
    (dict(packageRules=[dict(matchPackageNames=["library"], ignoreDeps=["local"])]), True),
    (dict(packageRules=[dict(matchDepNames=["local"], ignoreDeps=["library"])]), False),
    (dict(packageRules=[dict(matchDepNames=["local"], ignoreDeps=["local"])]), True),
    (dict(packageRules=[dict(matchJsonata=[
        "depName = 'local' and packageName = 'library' and depType = 'dependencies'"
    ], ignoreDeps=["local"])]), True),
    (dict(packageRules=[dict(matchJsonata=[
        "depName = 'library' and depType = 'dependencies'",
        "depName = 'local' and depType = 'peerDependencies'"
    ], ignoreDeps=["local"])]), False),
]

LOCAL_NAMES = ["root", "npm1", "npm2", "bun1", "bun2", "other"]
MANAGER_POLICY = dict(ignoreDeps=["root"], npm=dict(ignoreDeps=["npm1", "npm2"]),
                      bun=dict(ignoreDeps=["bun1", "bun2"]))

PROBE = """
import { readFileSync } from 'node:fs';
import { getConfig } from './lib/config/defaults.ts';
import { getManagerConfig, mergeChildConfig } from './lib/config/index.ts';
import { fetchUpdates } from './lib/workers/repository/process/fetch.ts';
import { extractPackageJson } from './lib/modules/manager/npm/extract/common/package-file.ts';
import { GlobalConfig } from './lib/config/global.ts';
import { extractPackageFile } from './lib/modules/manager/cargo/extract.ts';
import { normalizeDepNames } from './lib/workers/repository/extract/manager-files.ts';
import { resolveConfigPresets } from './lib/config/presets/index.ts';
import { applyPackageRules } from './lib/util/package-rules/index.ts';
import { compile } from './lib/util/template/index.ts';
GlobalConfig.set({localDir:process.env.HOME});
const {manifest,policy,aliases,exclusions,localNames} = JSON.parse(readFileSync(0,'utf8'));
const {config} = await resolveConfigPresets(policy);
const packageFile='Cargo.toml';
const {deps} = await extractPackageFile(manifest,packageFile);
const rows=[];
for (const dep of deps) {
  normalizeDepNames(dep);
  if (dep.skipReason || dep.currentValue !== '1.0.0' || dep.datasource !== 'crate') throw Error();
  const p=await applyPackageRules({...config,...dep,manager:'cargo',packageFile,enabled:true});
  rows.push([dep.packageName,dep.depName,dep.depType,p.enabled ? compile(p.groupName,p) : null]);
}
const skipped=[];
for (const [manager,[file,datasource,body]] of Object.entries(aliases)) {
  const found=manager==='cargo' ? await extractPackageFile(body,file) :
    extractPackageJson(JSON.parse(body),file);
  if (found.deps.length !== 1) throw Error();
  const [dep]=found.deps;
  normalizeDepNames(dep);
  if (dep.skipReason || dep.datasource !== datasource ||
      dep.depName !== 'local' || dep.packageName !== 'library') throw Error();
  for (const options of exclusions) {
    // This forces the pre-lookup path to terminate even on a non-match.
    // The pinned implementation checks ignoreDeps before the disabled flag.
    const item={packageFile:file,deps:[{...dep,enabled:false}]};
    await fetchUpdates({...getConfig(),baseBranch:'main',...options},{[manager]:[item]});
    skipped.push([manager,item.deps[0].skipReason]);
  }
}
const base={ignoreDeps:['root'],npm:{ignoreDeps:['npm1']},bun:{ignoreDeps:['bun1']}};
const child={npm:{ignoreDeps:['npm2']},bun:{ignoreDeps:['bun2']}};
const scoped=mergeChildConfig(mergeChildConfig(getConfig(),base),child);
const scopes={};
for (const manager of ['npm','bun']) {
  const item={packageFile:'package.json',deps:localNames.map(depName=>({
    depName,packageName:'library',datasource:'npm',depType:'dependencies',currentValue:'1.0.0',enabled:false
  }))};
  await fetchUpdates({...scoped,baseBranch:'main'},{[manager]:[item]});
  scopes[manager]=[getManagerConfig(scoped,manager).ignoreDeps,item.deps.map(dep=>dep.skipReason)];
}
console.log(JSON.stringify({rows,skipped,scopes}));
"""


def reference(root):
    verify(root)
    with TemporaryDirectory() as home:
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             "--input-type=module", "-e", PROBE], cwd=root,
            input=json.dumps(dict(manifest=MANIFEST, policy=POLICY, aliases=ALIASES, localNames=LOCAL_NAMES,
                                  exclusions=[policy for policy, _ in EXCLUSIONS])).encode(),
            env={"PATH": os.environ["PATH"], "HOME": home,
                 "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            capture_output=True, check=True, timeout=300,
        )
    result = load(result.stdout)
    require(result["skipped"] == [[manager, "ignored" if ignored else "disabled"]
                                  for manager in ALIASES for _, ignored in EXCLUSIONS])
    for manager in ("npm", "bun"):
        held = MANAGER_POLICY["ignoreDeps"] + MANAGER_POLICY[manager]["ignoreDeps"]
        require(result["scopes"][manager] == [held, [
            "ignored" if name in held else "disabled" for name in LOCAL_NAMES]])
    rows = sorted(result["rows"])
    require(rows == [
        ["checks", "checks", "dev-dependencies", "build"],
        ["compiler", "local", "build-dependencies", "local compiler"],
        ["core", "core", "dependencies", "runtime"],
        ["generator", "generator", "build-dependencies", "build"],
        ["runtime", "runtime", "dependencies", "runtime"],
        ["shared", "shared", "workspace.dependencies", "common"],
        ["tests", "tests", "dev-dependencies", None],
    ])
    return rows


def compare(rows, binary):
    expected = {}
    releases = {}
    for package, _, _, label in rows:
        if label is not None:
            expected.setdefault(label, []).append(package)
            releases["crate:" + package] = ["1.1.0"]
    inputs = dict(config=json.dumps(POLICY), releases=releases, files={"Cargo.toml": MANIFEST})

    def invoke(*args):
        run = subprocess.run([binary, *args], input=json.dumps(inputs).encode(), env={},
                             check=True, timeout=30, capture_output=True)
        require(not run.stderr)
        return load(run.stdout)

    report = invoke("plan")
    require(report["dependencies"] == len(rows) and not report["warnings"])
    require(len(report["groups"]) == len(expected))
    for group in report["groups"]:
        name = group["name"]
        require(group["display_group_name"] == name)
        members = expected.pop(name)
        updates = [u for job in group["jobs"] for u in job["updates"]]
        require(sorted(u["dep"]["name"] for u in updates) == members)
        require(all(u["next"] == "1.1.0" and u["dep"]["datasource"] == "crate" for u in updates))
        edited = MANIFEST
        for package in members:
            prefix = 'local = { package = "compiler", version' if package == "compiler" else package
            edited = edited.replace(prefix + ' = "1.0.0"', prefix + ' = "1.1.0"')
        require(invoke("patch", name) == {"Cargo.toml": edited})
    require(not expected)
    inputs["files"] = {"Cargo.toml": MANIFEST.replace("1.0.0", "1.1.0").replace(
        'tests = "1.1.0"', 'tests = "1.0.0"')}
    again = invoke("plan")
    require(not again["groups"] and not again["warnings"])

    for manager, (file, datasource, text) in ALIASES.items():
        for policy, ignored in EXCLUSIONS:
            releases = {} if ignored else {datasource + ":library": ["1.1.0"]}
            inputs.update(files={file: text}, config=json.dumps(policy), releases=releases)
            result = invoke("plan")
            require(result["dependencies"] == 1 and not result["warnings"])
            if ignored:
                require(not result["groups"])
            else:
                group, = result["groups"]
                job, = group["jobs"]
                update, = job["updates"]
                require(job["manager"] == manager and update["dep"]["name"] == "library")
                require(invoke("patch", group["name"]) == {file: text.replace("1.0.0", "1.1.0")})


    for manager in ("npm", "bun"):
        held = MANAGER_POLICY["ignoreDeps"] + MANAGER_POLICY[manager]["ignoreDeps"]
        for name in LOCAL_NAMES:
            manifest = json.dumps({"dependencies": {name: "npm:library@1.0.0"}})
            files = {"package.json": manifest}
            if manager == "bun":
                files["bun.lock"] = "{}"
            inputs.update(files=files, config=json.dumps(MANAGER_POLICY),
                          releases={} if name in held else {"npm:library": ["1.1.0"]})
            result = invoke("plan")
            require(result["dependencies"] == 1 and not result["warnings"])
            if name in held:
                require(not result["groups"])
            else:
                group, = result["groups"]
                job, = group["jobs"]
                require(job["manager"] == manager)
                require(invoke("patch", group["name"]) == {"package.json": manifest.replace("1.0.0", "1.1.0")})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        compare(reference(args.root), args.binary.resolve(strict=True))
        print(json.dumps(dict(revision=REVISION, typed=7, groups=4, edits=6, disabled=1, exclusions=len(EXCLUSIONS) * len(ALIASES), manager_exclusions=2 * len(LOCAL_NAMES))))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Cargo declaration type comparison failed")
