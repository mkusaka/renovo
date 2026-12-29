"""Read-only npm v3 development pins on the staged, hash-checked public graphs."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

from compare import load, require
from groups_oracle import verify
from public_yarn_pins import committed_check, override_policies

PROBE = r"""
import {readFileSync} from 'node:fs';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig, mergeChildConfig} from './lib/config/index.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {getNpmLock} from './lib/modules/manager/npm/extract/npm.ts';
import {updateDependency} from './lib/modules/manager/npm/update/dependency/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {resolveCurrentVersion} from './lib/workers/repository/process/lookup/current.ts';
import npm from './lib/modules/versioning/npm/index.ts';
GlobalConfig.set({localDir:process.env.HOME});
const {config} = await resolveConfigPresets({extends:[':pinDevDependencies']});
const policy = getManagerConfig(mergeChildConfig(getConfig(),config),'npm');
const outputs=[];
for (const [index,{manifest,policyInput}] of JSON.parse(readFileSync(0,'utf8')).entries()) {
  const {lockedVersions,lockfileVersion}=await getNpmLock(index+'.json');
  if(lockfileVersion!==3) throw Error('Unsupported lock');
  const packageFile='package.json';
  const {config:override} = await resolveConfigPresets(policyInput);
  const scoped = getManagerConfig(mergeChildConfig(getConfig(),override),'npm');
  let fileContent=manifest,pins=0,subset=manifest,excluded=0;
  for(const dep of extractPackageJson(JSON.parse(manifest),packageFile).deps){
    if(dep.depType!=='devDependencies') continue;
    normalizeDepNames(dep);
    const selected=await applyPackageRules({...policy,...dep,packageFile});
    const strategy=resolveRangeStrategy(selected);
    const locked=lockedVersions[dep.packageName];
    if(strategy!=='pin'||dep.skipReason||!locked||!npm.matches(locked,dep.currentValue)) throw Error('Unresolved');
    const pin=resolveCurrentVersion(dep.currentValue,locked,npm,strategy,locked,[{version:locked}]);
    if(pin!==locked) throw Error('Unexpected resolution');
    if(npm.isSingleVersion(dep.currentValue)) continue;
    const decision=resolveRangeStrategy(await applyPackageRules({...scoped,...dep,packageFile}));
    if(decision==='pin') {
      subset=updateDependency({fileContent:subset,packageFile,upgrade:{
        ...dep,updateType:'pin',isPin:true,newValue:pin,newVersion:pin
      }});
      if(!subset) throw Error('No subset');
    } else if (decision==='bump') excluded++;
    else throw Error('Unexpected strategy');
    fileContent=updateDependency({fileContent,packageFile,upgrade:{
      ...dep,updateType:'pin',isPin:true,newValue:pin,newVersion:pin
    }});
    if(!fileContent) throw Error('No pin');
    pins++;
  }
  if(excluded!==1) throw Error('No single exception');
  outputs.push({manifest:fileContent,pins,subset});
}
console.log(JSON.stringify({outputs}));
"""


def compare(root, binary, cases):
    verify(root)
    policy = '{"extends":[":pinDevDependencies"]}'
    accepted = []
    for manifest, lock, count in cases:
        envelope = dict(schema=1, manifest=manifest, lock=lock, config=policy)
        result = subprocess.run([binary, "preview-npm-dev-pins", "--policy"],
                                input=json.dumps(envelope).encode(), env={},
                                capture_output=True, timeout=30)
        if count is None:
            require(result.returncode > 0 and not result.stdout)
            continue
        require(result.returncode == 0 and not result.stderr)
        preview = load(result.stdout)
        require(preview["pins"] == count and not preview["full_config_supported"])
        expected = load(lock)
        for name in expected["packages"][""]["devDependencies"]:
            installed = expected["packages"]["node_modules/" + name]["version"]
            expected["packages"][""]["devDependencies"][name] = installed
        require(load(preview["lock"]) == expected)
        _, conflict = override_policies(manifest)
        subset_input = dict(envelope, config=json.dumps(conflict))
        data = json.dumps(subset_input).encode()
        rejected = subprocess.run([binary, "preview-npm-dev-pins", "--policy"], input=data,
                                  env={}, capture_output=True, timeout=30)
        require(rejected.returncode > 0 and not rejected.stdout)
        subset = load(subprocess.run([binary, "preview-npm-dev-pins", "--selected"], input=data,
                                     env={}, capture_output=True, timeout=30, check=True).stdout)
        require(subset["excluded_declarations"] == 1 and subset["pins"] == count - 1)
        name, = conflict["packageRules"][0]["matchDepNames"]
        expected["packages"][""]["devDependencies"][name] = load(manifest)["devDependencies"][name]
        require(load(subset["lock"]) == expected)
        accepted.append((envelope, preview, conflict, subset))
    require(len(accepted) == 2 and len(cases) == 4)
    with tempfile.TemporaryDirectory() as home:
        for index, (original, *_rest) in enumerate(accepted):
            (Path(home) / f"{index}.json").write_bytes(original["lock"].encode())
        manifests = [dict(manifest=original["manifest"], policyInput=conflict)
                     for original, _, conflict, _ in accepted]
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             "--input-type=module", "-e", PROBE], cwd=root, input=json.dumps(manifests).encode(),
            env=dict(HOME=home, PATH=os.environ["PATH"], LOG_LEVEL="fatal", RENOVATE_X_IGNORE_RE2="true"),
            check=True, timeout=300, capture_output=True)
    for (original, preview, conflict, subset), upstream in zip(accepted, load(result.stdout)["outputs"], strict=True):
        require(preview["pins"] == upstream["pins"])
        for selected, candidate, field, policy_text in (
                (False, preview, "manifest", policy), (True, subset, "subset", json.dumps(conflict))):
            require(candidate["manifest"] == upstream[field])
            request = dict(original, config=policy_text, candidate_manifest=upstream[field],
                           candidate_lock=candidate["lock"])
            command = [binary, "verify-npm-dev-pins"]
            if selected:
                command.append("--selected")
            checked = subprocess.run(command, input=json.dumps(request).encode(),
                                     capture_output=True, check=True, env={}, timeout=30)
            require(load(checked.stdout) == dict(schema=1, pins=candidate["pins"],
                                                 excluded_declarations=int(selected),
                                                 repeat_pins=0, full_config_supported=False))
            committed_check(binary, command[1], request, checked.stdout, pnpm=False, selected=selected)
    return dict(full=sum(row[1]["pins"] for row in accepted), selected=sum(row[3]["pins"] for row in accepted))
