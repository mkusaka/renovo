"""Read-only npm v3 development pins on the staged, hash-checked public graphs."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

from compare import load, require
from groups_oracle import verify
from public_yarn_pins import committed_check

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
for (const [index,manifest] of JSON.parse(readFileSync(0,'utf8')).entries()) {
  const {lockedVersions,lockfileVersion}=await getNpmLock(index+'.json');
  if(lockfileVersion!==3) throw Error('Unsupported lock');
  const packageFile='package.json';
  let fileContent=manifest,pins=0;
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
    fileContent=updateDependency({fileContent,packageFile,upgrade:{
      ...dep,updateType:'pin',isPin:true,newValue:pin,newVersion:pin
    }});
    if(!fileContent) throw Error('No pin');
    pins++;
  }
  outputs.push({manifest:fileContent,pins});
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
        accepted.append((envelope, preview))
    require(len(accepted) == 2 and len(cases) == 4)
    with tempfile.TemporaryDirectory() as home:
        for index, (original, _) in enumerate(accepted):
            (Path(home) / f"{index}.json").write_bytes(original["lock"].encode())
        manifests = [original["manifest"] for original, _ in accepted]
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             "--input-type=module", "-e", PROBE], cwd=root, input=json.dumps(manifests).encode(),
            env=dict(HOME=home, PATH=os.environ["PATH"], LOG_LEVEL="fatal", RENOVATE_X_IGNORE_RE2="true"),
            check=True, timeout=300, capture_output=True)
    for (original, preview), upstream in zip(accepted, load(result.stdout)["outputs"], strict=True):
        require(preview["pins"] == upstream["pins"] and preview["manifest"] == upstream["manifest"])
        request = dict(original, candidate_manifest=upstream["manifest"], candidate_lock=preview["lock"])
        checked = subprocess.run([binary, "verify-npm-dev-pins"], input=json.dumps(request).encode(),
                                 capture_output=True, check=True, env={}, timeout=30)
        require(load(checked.stdout) == dict(schema=1, pins=upstream["pins"], excluded_declarations=0,
                                             repeat_pins=0, full_config_supported=False))
        committed_check(binary, "verify-npm-dev-pins", request, checked.stdout, pnpm=False, selected=False)
    return sum(preview["pins"] for _, preview in accepted)
