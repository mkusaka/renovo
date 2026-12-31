"""Measure a read-only disabled-automerge control on the staged Pi manifest."""
import argparse
import json
import os
from pathlib import Path
import subprocess

from best_practices_oracle import PI, ROOT
from compare import load, require
from groups_oracle import verify
from public_corpus import read_files


PROBE = """
import {readFileSync} from 'node:fs';
import json5 from 'json5';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig, mergeChildConfig} from './lib/config/index.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
const {raw,manifest}=JSON.parse(readFileSync(0,'utf8'));
const original=json5.parse(raw);
const rootDisabled=structuredClone(original);
rootDisabled.automerge=false;
const disabled=structuredClone(rootDisabled);
for (const rule of disabled.packageRules) {
  if (Object.hasOwn(rule,'automerge')) rule.automerge=false;
}
const findings=[];
for (const policy of [original,rootDisabled,disabled]) {
  const {config}=await resolveConfigPresets(policy);
  const opts=getManagerConfig(mergeChildConfig(getConfig(),config),'npm');
  for (const updateType of ['minor','patch']) {
    const result=await applyPackageRules({...opts,manager:'npm',datasource:'npm',depType:'devDependencies',
      depName:'typescript',packageName:'typescript',currentValue:manifest.devDependencies.typescript,
      packageFile:'package.json',updateType});
    findings.push({automerge:result.automerge,platformAutomerge:result.platformAutomerge,
                   groupName:result.groupName,minimumReleaseAge:result.minimumReleaseAge});
  }
}
console.log(JSON.stringify({findings}));
"""


def run(stage, root, binary, *, baseline_only=False):
    verify(root)
    fixtures = load((ROOT / "fixtures/public-corpus.json").read_bytes())
    files = read_files(stage / PI, {path: fixtures[PI]["files"][path]
                                   for path in ("package.json", "renovate.json5")})
    probe = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(dict(raw=files["renovate.json5"],
                                       manifest=load(files["package.json"]))).encode(),
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
        capture_output=True, check=True, timeout=90,
    )
    findings = load(probe.stdout)["findings"]
    group = "npm non-major development dependencies"
    known = dict(platformAutomerge=False, groupName=group, minimumReleaseAge="7 days")
    require(findings == [dict(known, automerge=True)] * 4 + [dict(known, automerge=False)] * 2)
    supported = {"packageRules": [{"matchPackageNames": ["typescript"], "groupName": group}]}
    disabled = dict(supported, automerge=False, platformAutomerge=False)
    cases = {"baseline": json.dumps(supported), "disabled": json.dumps(disabled),
             "active": json.dumps(dict(supported, automerge=True, platformAutomerge=False)),
             "platform_only": json.dumps(dict(supported, platformAutomerge=False)),
             "scoped_active": json.dumps(dict(disabled, packageRules=[
                 dict(supported["packageRules"][0], automerge=True)])),
             "scoped_disabled": json.dumps(dict(disabled, packageRules=[
                 dict(supported["packageRules"][0], automerge=False)])),
             "original": files["renovate.json5"]}
    for target in ("7.2.0", "7.0.3"):
        baseline = None
        for label, config in cases.items():
            request = dict(files={"package.json": files["package.json"]}, config=config,
                           releases={"npm:typescript": [target]})
            output = subprocess.run([binary, "plan"], env={}, input=json.dumps(request).encode(),
                                    capture_output=True, timeout=15)
            if label == "baseline":
                require(output.returncode == 0 and not output.stderr)
                result = load(output.stdout)
                group_result, = result["groups"]
                update, = group_result["jobs"][0]["updates"]
                require(group_result["name"] == group and update["dep"]["name"] == "typescript"
                        and update["next"] == "^" + target)
                baseline = output.stdout
            elif label == "disabled" and not baseline_only:
                require(output.returncode == 0 and not output.stderr and output.stdout == baseline)
            else:
                require(output.returncode == 1 and not output.stdout
                        and output.stderr == b"renovo: invalid or unsupported config\n")
    return dict(original_effective_automerge=True, disabled_probe_effective_automerge=False,
                disabled_plan_matches=2 * int(not baseline_only), disabled_native_rejections=2 * int(baseline_only),
                pinned_rule_decisions=len(findings), active_or_full_policy_rejections=10)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--baseline-only", action="store_true", help="expect the disabled projection to remain held")
    args = parser.parse_args()
    try:
        print(json.dumps(run(args.corpus, args.root, args.binary.resolve(strict=True),
                             baseline_only=args.baseline_only)))
    except (KeyError, OSError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "Pi disabled automerge comparison failed\n")
