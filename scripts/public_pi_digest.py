"""Compare read-only reviewed Pi action digests using the original public workflow."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from best_practices_oracle import PI, ROOT, WORKFLOW, capture, compare_inspections
from compare import REVISION, load, require
from digest_oracle import NOW
from public_corpus import read_files


AGE = 606600
AGES = (None, AGE - 1, AGE, AGE + 1)
POLICY = {
    "minimumReleaseAge": "7 days",
    "minimumReleaseAgeBuffer": "30 minutes",
    "packageRules": [{
        "matchManagers": ["github-actions"], "matchUpdateTypes": ["digest"],
        "groupName": "github-actions non-major updates",
    }],
}
ACTIONS = {
    "actions/checkout": ("v7.0.1", "3d3c42e5aac5ba805825da76410c181273ba90b1"),
    "pnpm/action-setup": ("v6.0.10", "0977fd99725f1db4007ccb2928dbb4e90d06cc86"),
    "actions/setup-node": ("v7.0.0", "820762786026740c76f36085b0efc47a31fe5020"),
}
PROBE = """
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import json5 from 'json5';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig,mergeChildConfig} from './lib/config/index.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {extractPackageFile} from './lib/modules/manager/github-actions/extract.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {checkMinimumReleaseAge} from './lib/util/minimum-release-age.ts';
const {raw,workflow,file,now,ages,actions,projected,directory}=JSON.parse(readFileSync(0,'utf8'));
GlobalConfig.set({localDir:directory});
mock.timers.enable({apis:['Date'],now:now*1000});
const {config}=await resolveConfigPresets(json5.parse(raw));
const reports=[];
for (const policy of [config,projected]) {
  const options=getManagerConfig(mergeChildConfig(getConfig(),policy),'github-actions');
  const {deps: inventory}=await extractPackageFile(workflow,file,options);
  const deps=inventory.filter(dep=>dep.depType==='action' && dep.datasource==='github-tags');
  if(deps.length!==Object.keys(actions).length) throw Error('unexpected workflow inventory');
  const byName={};
  for (const dep of deps) {
    normalizeDepNames(dep);
    if (!actions[dep.depName] || dep.depType!=='action' || dep.packageName!==dep.depName ||
        dep.datasource!=='github-tags' || byName[dep.depName]) throw Error('unexpected action');
    const [tag,current]=actions[dep.depName];
    if(dep.currentValue!==tag || dep.currentDigest!==current) throw Error('unexpected pinned ref');
    const resolved=await resolveUpdateTypeConfig({...options,...dep,manager:'github-actions',packageFile:file},'digest');
    byName[dep.depName]=ages.map(age=>{
      const check=checkMinimumReleaseAge(resolved,age===null?null:new Date((now-age)*1000).toISOString());
      return {update_type:'digest',group:resolved.groupName,
              minimum_group_size:resolved.minimumGroupSize,minimum_age_seconds:check.minimumReleaseAgeMs/1000,
              status:!resolved.enabled?'disabled':check.isPending
                ?(age===null?'missing_timestamp':'too_recent'):'checks_passed'};
    });
  }
  reports.push(byName);
}
console.log(JSON.stringify({reports}));
"""


def review_request(source, raw, action, age):
    tag, current = ACTIONS[action]
    synthetic = "a" * 40
    return dict(schema=1, file=WORKFLOW, workflow=source, config=raw, action=action, tag=tag,
                current=current, next=synthetic, metadata={"sha": synthetic}, occurrences=1,
                source_sha256=hashlib.sha256(source.encode()).hexdigest(), now=NOW,
                published=None if age is None else NOW - age)


def reference(root, raw, source):
    with TemporaryDirectory() as directory:
        result = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", "--allow-fs-read=" + directory,
             "--input-type=module", "-e", PROBE],
            input=json.dumps(dict(raw=raw, workflow=source, file=WORKFLOW, now=NOW, ages=AGES,
                                  actions=ACTIONS, projected=POLICY, directory=directory)).encode(),
            cwd=root, env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            capture_output=True, check=True, timeout=120,
        )
    original, projected = load(result.stdout)["reports"]
    expected = [dict(update_type="digest", group=POLICY["packageRules"][0]["groupName"],
                     minimum_group_size=1, minimum_age_seconds=AGE, status=status)
                for status in ("missing_timestamp", "too_recent", "checks_passed", "checks_passed")]
    require(original == projected == dict.fromkeys(ACTIONS, expected))
    return original


def review(binary, request):
    return subprocess.run([binary, "review-digest"], input=json.dumps(request).encode(),
                          env={}, capture_output=True, timeout=15)


def compare(binary, raw, source, expected):
    for action, facts in expected.items():
        rejected = review(binary, review_request(source, raw, action, AGE))
        require(rejected.returncode == 1 and not rejected.stdout
                and rejected.stderr == b"renovo: invalid digest review\n")
        for age, fact in zip(AGES, facts, strict=True):
            result = review(binary, review_request(source, json.dumps(POLICY), action, age))
            require(result.returncode == 0 and not result.stderr and load(result.stdout) == fact)


def run(root, binary, corpus):
    inventory = load((ROOT / "fixtures/public-corpus.json").read_bytes())
    files = read_files(corpus / PI, {path: inventory[PI]["files"][path]
                                   for path in (WORKFLOW, "renovate.json5")})
    raw, source = files["renovate.json5"], files[WORKFLOW]
    case = dict(project=PI, raw=raw, workflow=source)
    inspections = capture(root, [case])[PI]
    compare_inspections(binary, case, inspections)
    compare(binary, raw, source, reference(root, raw, source))
    return dict(revision=REVISION, digest_reviews=len(ACTIONS) * len(AGES),
                original_policy_rejections=len(ACTIONS), full_config_supported=False)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(run(args.root, args.binary.resolve(strict=True), args.corpus)))
    except (KeyError, OSError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "public Pi digest comparison failed\n")
