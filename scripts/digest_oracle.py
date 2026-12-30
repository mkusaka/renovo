"""Compare hypothetical action pins and reviewed SHA refreshes offline.

Use the pinned checkout prepared by verify_reference.sh. Only the tag response
and clock are fixtures. Renovate extracts, classifies and checks the update.
No lookup authority, patch generation or publication is exercised.
"""
import argparse
import hashlib
import json
import os
import re
from pathlib import Path
import subprocess
import sys

from compare import REVISION, load, require
from groups_oracle import verify

NOW = 1_700_000_000
AGE = 7 * 86400
PROBE = r"""
import { readFileSync } from 'node:fs';
import { mock } from 'node:test';
import { GlobalConfig } from './lib/config/global.ts';
import { getConfig } from './lib/config/defaults.ts';
import { resolveConfigPresets } from './lib/config/presets/index.ts';
import { getDatasourceFor } from './lib/modules/datasource/common.ts';
import { extractPackageFile } from './lib/modules/manager/github-actions/extract.ts';
import { normalizeDepNames } from './lib/workers/repository/extract/manager-files.ts';
import { lookupUpdates } from './lib/workers/repository/process/lookup/index.ts';
import { generateBranchName } from './lib/workers/repository/updates/branch-name.ts';
import { resolveUpdateTypeConfig } from './lib/workers/repository/process/lookup/filter-checks.ts';
import { calculateMinimumReleaseAgeMs } from './lib/util/minimum-release-age.ts';
GlobalConfig.set({localDir:process.cwd()});
const rows=JSON.parse(readFileSync(0, 'utf8'));
mock.timers.enable({apis:['Date'],now:rows[0].now*1000});
const tags=getDatasourceFor('github-tags');
tags.getDigest=async()=>{ throw Error('Unexpected second lookup'); };
const reports=[];
for(const row of rows) {
  const input=JSON.parse(row.config);
  const policy=(await resolveConfigPresets(input)).config;
  const options={...getConfig(),...policy,manager:'github-actions',
                 pinDigests:true,internalChecksFilter:'strict',packageFile:row.file};
  const {deps}=await extractPackageFile(row.workflow,row.file,options);
  if(deps.length!==1 || deps[0].datasource!=='github-tags' || deps[0].currentValue!==row.tag)
    throw Error('Action extraction mismatch');
  const [dep]=deps;
  if (row.current!==row.tag && dep.currentDigest!==row.current)
    throw Error('Action commit mismatch');
  normalizeDepNames(dep);
  const repository=row.action.split('/').slice(0,2).join('/');
  if (dep.depType!=='action' || dep.depName!==repository || dep.packageName!==repository)
    throw Error('Action lookup identity mismatch');
  const release={version:row.tag,newDigest:row.metadata.sha};
  if(row.published!==null) release.releaseTimestamp=new Date(row.published*1000).toISOString();
  tags.getReleases=async()=>({releases:[release]});
  const config={...options,...dep};
  const {val}= (await lookupUpdates(config)).unwrap();
  if(!val || val.warnings.length || val.updates.length!==1 || val.updates[0].newDigest!==row.next)
    throw Error('Unexpected update result');
  const [update]=val.updates;
  const resolved=await resolveUpdateTypeConfig(config,update.updateType);
  let group=resolved.groupName;
  if (input.extends?.includes('group:allDigest')) {
    const branch={...resolved,...update,groupName:resolved.groupName,
                  groupSlug:resolved.groupSlug,branchPrefix:'',branchTopic:'single',
                  branchName:'{{branchTopic}}',group:{branchTopic:'group-{{groupSlug}}'}};
    generateBranchName(branch);
    if (update.updateType==='pinDigest' && branch.branchName==='single' && !branch.groupName) {
      group=`${dep.datasource}:${dep.depName}`;
    } else if (update.updateType==='digest' && branch.branchName===`group-${branch.groupSlug}`
               && branch.groupName) {
      group=`${branch.groupName} [${branch.groupSlug}]`;
    } else {
      throw Error('Unexpected digest grouping');
    }
  }
  reports.push({
    update_type:update.updateType,group,
    minimum_age_seconds:calculateMinimumReleaseAgeMs(resolved)/1000,
    minimum_group_size:resolved.minimumGroupSize,
    status:!resolved.enabled?'disabled':update.pendingChecks?
      (row.published===null?'missing_timestamp':'too_recent'):'checks_passed'
  });
}
console.log(JSON.stringify({reports}));
"""


def cases():
    config = {
        "minimumReleaseAge": "7 days",
        "minimumReleaseAgeBuffer": None,
        "minimumReleaseAgeBehaviour": "timestamp-required",
        "minimumGroupSize": 1,
        "patch": {"enabled": False},
        "digest": {"minimumReleaseAge": "1 day"},
        "pinDigest": {"minimumReleaseAge": "2 days"},
        "packageRules": [{
            "matchManagers": ["github-actions"],
            "matchUpdateTypes": ["minor", "patch", "digest", "pinDigest"],
            "minimumReleaseAge": "7 days",
            "groupName": "actions",
        }],
    }
    rows = []
    tag, sha = "v1.2.3", "b" * 40
    for current in (tag, "a" * 40):
        ref = tag if current == tag else f"{current} # {tag}"
        for age in (None, AGE - 1, AGE, AGE + 1):
            action = f"example/widget{len(rows)}/install"
            source = f"jobs:\n  build:\n    steps:\n      - uses: {action}@{ref}\n"
            rows.append({
                "schema": 1, "file": ".github/workflows/fixture.yml", "workflow": source,
                "config": json.dumps(config), "action": action, "tag": tag,
                "source_sha256": hashlib.sha256(source.encode()).hexdigest(),
                "current": current, "next": sha, "occurrences": 1, "metadata": {"sha": sha},
                "now": NOW, "published": None if age is None else NOW - age,
            })
    # A bare tag is a pinDigest. A commit on the same tag is a digest
    # refresh. A local kind override can re-enable only the latter.
    for source in [rows[2], rows[6]]:
        for override in (False, True):
            policy = load(source["config"])
            policy["extends"] = [":disableDigestUpdates"]
            if override:
                policy["digest"]["enabled"] = True
            rows.append(dict(source, config=json.dumps(policy)))
    return rows


def slug_overrides(pin, refresh):
    for row in (pin, refresh):
        policy = load(row["config"])
        policy["extends"] = ["group:allDigest"]
        policy["packageRules"] = [{
            "matchPackageNames": ["/".join(row["action"].split("/")[:2])],
            "groupSlug": "reviewed-digests",
        }]
        yield dict(row, config=json.dumps(policy))


def approved_examples(root, template):
    # Exercise individual step lines in isolation. A whole upstream workflow
    # can use several tags for the same action and cannot share one approval.
    folder = root / "lib/modules/manager/github-actions/__fixtures__"
    expected = {
        2: ("e344d569ccbfcbfc42d75e7b2a990479a1e82ab54233494aef735cfb930b5a39",
            ["renovate: tag=", "tag=", "renovate: tag="]),
        4: ("38e186bb3181468d78f608f775d5175e1be9ef0813d1c8ace8f3b3e6137f9ceb",
            ["", "@", "pin @", "tag=", ""]),
    }
    pattern = re.compile(r"      - uses: ([\w./-]+)@([0-9a-f]{40}) +# +"
                         r"(renovate: tag=|tag=|pin @|@|)(v\d+\.\d+\.\d+)")
    rows = []
    for number, (digest, forms) in expected.items():
        data = (folder / f"workflow_{number}.yml").read_bytes()
        require(hashlib.sha256(data).hexdigest() == digest)
        observed = []
        for line in data.decode().splitlines():
            if match := pattern.fullmatch(line):
                action, current, form, tag = match.groups()
                observed.append(form)
                workflow = f"jobs:\n  build:\n    steps:\n{line}\n"
                rows.append(dict(template, action=action, current=current, tag=tag,
                                 workflow=workflow, source_sha256=hashlib.sha256(workflow.encode()).hexdigest()))
        require(observed == forms)
    return rows


def compare(root, binary):
    verify(root)
    rows = cases()
    examples = approved_examples(root, rows[6])
    rows.extend(examples)
    rows.extend(slug_overrides(rows[2], rows[6]))
    probe = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(rows).encode(), capture_output=True, check=True, timeout=300,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    reference = load(probe.stdout)["reports"]
    require(len(reference) == len(rows))
    for row, expected in zip(rows, reference, strict=True):
        proc = subprocess.run([binary, "review-digest"], input=json.dumps(row).encode(),
                              capture_output=True, check=True, timeout=30, env={})
        require(not proc.stderr and load(proc.stdout) == expected)
    for kind in ("digest", "pinDigest"):
        require([r["status"] for r in reference[:8] if r["update_type"] == kind] ==
                ["missing_timestamp", "too_recent", "checks_passed", "checks_passed"])
    require([(r["update_type"], r["status"]) for r in reference[8:12]] == [
        ("pinDigest", "checks_passed"), ("pinDigest", "checks_passed"),
        ("digest", "disabled"), ("digest", "checks_passed"),
    ])
    require(all(r == reference[6] for r in reference[12:12 + len(examples)]))
    require([(r["update_type"], r["group"], r["status"]) for r in reference[-2:]] == [
        ("pinDigest", "github-tags:example/widget2", "checks_passed"),
        ("digest", "all digest updates [reviewed-digests]", "checks_passed"),
    ])
    # Bind each changed source again so the hold verifies annotation
    # ownership rather than merely detecting a stale content hash.
    for row in examples:
        workflow = row["workflow"].rstrip("\n") + " # extra\n"
        changed = dict(row, workflow=workflow, source_sha256=hashlib.sha256(workflow.encode()).hexdigest())
        result = subprocess.run([binary, "review-digest"], input=json.dumps(changed).encode(),
                                capture_output=True, timeout=30, env={})
        require(result.returncode == 1 and not result.stdout)
    return {"revision": REVISION, "cases": len(rows), "fixture_lines": len(examples),
            "annotation_holds": len(examples), "different": 0}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", default="target/debug/renovo")
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary), sort_keys=True))
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError):
        print("Action digest reference comparison failed.", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
