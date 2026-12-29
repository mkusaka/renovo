"""Compare a local Yarn v1 dev pin preview to the pinned upstream npm manager."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from compare import REVISION, load, require
from groups_oracle import verify
from public_corpus import read_files
from public_yarn_graph import PROJECT

PROBE = r"""
import {readFileSync} from 'node:fs';
import json5 from 'json5';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig, mergeChildConfig} from './lib/config/index.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {getYarnLock} from './lib/modules/manager/npm/extract/yarn.ts';
import {updateDependency} from './lib/modules/manager/npm/update/dependency/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {resolveCurrentVersion} from './lib/workers/repository/process/lookup/current.ts';
import npm from './lib/modules/versioning/npm/index.ts';
GlobalConfig.set({localDir:process.env.HOME});
const {raw, manifest} = JSON.parse(readFileSync(0,'utf8'));
const {config} = await resolveConfigPresets(json5.parse(raw));
const policy = getManagerConfig(mergeChildConfig(getConfig(),config),'npm');
const old = await getYarnLock('original.lock');
const next = await getYarnLock('preview.lock');
if (!old.isYarn1 || !next.isYarn1) throw Error('Expected Yarn Classic');
const expected = {...old.lockedVersions};
const packageFile = 'package.json';
let fileContent = manifest;
let pins = 0;
for (const dep of extractPackageJson(JSON.parse(manifest),packageFile).deps) {
  if (dep.depType !== 'devDependencies') continue;
  normalizeDepNames(dep);
  const selected = await applyPackageRules({...policy,...dep,packageFile});
  const strategy = resolveRangeStrategy(selected);
  if (strategy !== 'pin' || dep.skipReason) throw Error('Unexpected dev policy');
  const descriptor = dep.packageName+'@'+dep.currentValue;
  const locked = old.lockedVersions[descriptor];
  if (!locked || !npm.matches(locked,dep.currentValue)) throw Error('Unresolved selector');
  const resolved = resolveCurrentVersion(dep.currentValue,locked,npm,strategy,locked,[{version:locked}]);
  const pin = npm.getPinnedValue?.(resolved) ?? resolved;
  if (pin !== locked) throw Error('Unexpected pin');
  if (npm.isSingleVersion(dep.currentValue)) continue;
  delete expected[descriptor];
  expected[dep.packageName+'@'+pin] = locked;
  fileContent = updateDependency({fileContent,packageFile,upgrade:{
     ...dep,updateType:'pin',isPin:true,newValue:pin,newVersion:pin
  }});
  if (!fileContent) throw Error('Unapplied pin');
  pins++;
}
const entries = x => JSON.stringify(Object.entries(x).sort());
if (entries(expected) !== entries(next.lockedVersions)) throw Error('Graph mismatch');
console.log(JSON.stringify({pins,fileContent,selectors:Object.keys(expected).length}));
"""


def compare(root, binary, corpus):
    verify(root)
    inventory = load((Path(__file__).resolve().parents[1] / "fixtures/public-corpus.json").read_bytes())
    files = read_files(corpus / PROJECT, inventory[PROJECT]["files"])
    manifest, lock = files["package.json"], files["yarn.lock"]

    def preview(body, graph):
        data = json.dumps(dict(schema=1, manifest=body, lock=graph)).encode()
        proc = subprocess.run([binary, "preview-yarn-dev-pins"], input=data, env={},
                              capture_output=True, timeout=30, check=True)
        require(not proc.stderr)
        return load(proc.stdout)

    result = preview(manifest, lock)
    require(result["schema"] == 1 and result["pins"] == 11)
    require(preview(result["manifest"], result["lock"]) == dict(result, pins=0))
    with tempfile.TemporaryDirectory() as scratch:
        for name, text in (("original.lock", lock), ("preview.lock", result["lock"])):
            (Path(scratch) / name).write_bytes(text.encode())
        payload = json.dumps(dict(raw=files["renovate.json5"], manifest=manifest)).encode()
        proc = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={scratch}",
             "--input-type=module", "-e", PROBE], cwd=root, input=payload,
            env=dict(HOME=scratch, PATH=os.environ["PATH"], LOG_LEVEL="fatal", RENOVATE_X_IGNORE_RE2="true"),
            check=True, timeout=300, capture_output=True)
        reference = load(proc.stdout)
    require(reference["fileContent"] == result["manifest"])
    require(reference["pins"] == result["pins"] and reference["selectors"] == 239)
    return dict(revision=REVISION, pins=result["pins"], selectors=reference["selectors"],
                manifest_match=True, repeat_pins=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary, args.corpus), sort_keys=True))
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError):
        sys.exit("Public Yarn pin comparison failed")
