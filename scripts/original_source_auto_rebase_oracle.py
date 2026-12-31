"""Ordinary original source-auto rebase intent expectations and optional replay.

Exact fixed source reuse.ts/positive specs and original raw profile/group
receipts. Scoped synthetic existing-PR ledger only; no source project runtime,
real provider, Git modification or authorization. Optional source-reference
uses fixed upstream function with inert platform/SCM methods, not live SCM.
"""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
from best_practices_oracle import ESLINT, PI, equal
from compare import REVISION, load, require

ROOT = Path(__file__).resolve().parents[1]
FIXTURE_SHA = "4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9"
SOURCE_FILES = {
    "lib/workers/repository/update/branch/reuse.ts": "27d1ab0d218b3705fe58387c11fdf166c59b7f613481a44fa3e7af95f5886e0c",
    "lib/workers/repository/update/branch/reuse.spec.ts": "aca304309484706a7c6ac6ed7efbd17e1217ce96a13a2f3278878123ff8a21c5",
    "lib/config/options/index.ts": "46790ebd3497e2a10492eba8694e9fd7074fe3cfcea443fc177dcd6d4a11de81",
}
# Exact earlier actual disposable local commit evidence, reused only as head
# identity in a scoped synthetic existing-PR ledger (not actual current PRs).
HEADS = {
    PI: "58c3ba28683f57ea02b04c3417e96b0fb690ec87906eb8fec6d91cd3a284daee",
    ESLINT: "b5a7c6a5342dc4a79023f94fe421c262b8825a10",
}


def row(name, project, mode, reason, needed, action, *, behind=True, keep=False,
        queue=False, force=False, conflicted=False, modified=False, pending=False):
    return dict(name=name, project=project, behind=behind,
                observation=dict(source_mode="auto", keep_updated=keep, merge_queue=queue,
                                 force_up_to_date=force, conflicted=conflicted, branch_modified=modified),
                expected=dict(effective_mode=mode, reason=reason, source_automerge=project == PI,
                              source_rebase_needed=needed, branch_modified=modified, pending=pending),
                action=action)


# Independent fixed-source positive precedence and branch reuse cases, plus
# one existing native ordinary duplicate-pending suppression observation.
CASES = [
    row("pi_source_automerge", PI, "behind-base-branch", "source_automerge", True, "rebase"),
    row("pi_queue_before_automerge", PI, "conflicted", "merge_queue", False, "unchanged", queue=True),
    row("pi_queue_conflict", PI, "conflicted", "merge_queue", True, "rebase", queue=True, conflicted=True),
    row("pi_keep_before_queue", PI, "behind-base-branch", "keep_updated", True, "rebase", keep=True, queue=True),
    row("pi_modified_behind", PI, "behind-base-branch", "source_automerge", True, "unchanged", modified=True),
    row("pi_already_pending", PI, "behind-base-branch", "source_automerge", True, "unchanged", pending=True),
    row("eslint_default_conflicted_mode", ESLINT, "conflicted", "default_conflicted", False, "unchanged"),
    row("eslint_conflict", ESLINT, "conflicted", "default_conflicted", True, "rebase", behind=False, conflicted=True),
    row("eslint_force_up_to_date", ESLINT, "behind-base-branch", "force_up_to_date", True, "rebase", force=True),
    row("eslint_keep_before_queue", ESLINT, "behind-base-branch", "keep_updated", True, "rebase", keep=True, queue=True),
    row("eslint_queue_before_force", ESLINT, "conflicted", "merge_queue", False, "unchanged", queue=True, force=True),
    row("eslint_modified_conflict", ESLINT, "conflicted", "default_conflicted", True, "unchanged",
        behind=False, conflicted=True, modified=True),
]


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def source_inputs(reference):
    for path, digest in SOURCE_FILES.items():
        equal(sha((reference/path).read_bytes()), digest)
    raw = (ROOT/"tests/support/original_complete_tree_cases.json").read_bytes()
    equal(sha(raw), FIXTURE_SHA)
    frozen = load(raw)
    profiles = {}
    for project in (ESLINT, PI):
        s = frozen["projects"][project]
        receipt = s["expected_pin_receipt"]
        config = s["profile"]["config"]
        equal(sha(config.encode()), receipt["config_sha256"])
        raw_rules = s["profile"]["rules"]
        equal(sha(raw_rules.encode()), s["profile"]["basis"]["rules_sha256"])
        rules = json.loads(raw_rules)
        require(isinstance(rules, list))
        equal(len(rules), 793 if project == ESLINT else 796)
        require(not any("rebaseWhen" in rule for rule in rules))
        source_auto = project == PI
        members = [dict(file="package.json", manager="npm", datasource="npm", name=name,
                        current=current, next=target, automerge=source_auto,
                        platform_automerge=not source_auto, automerge_type="pr")
                   for name, current, target in receipt["selected"]]
        group = dict(name=receipt["source_branch"], updates=[
            dict(dep={k:m[k] for k in ("file","manager","datasource","name","current")}, next=m["next"])
            for m in members
        ])
        profiles[project] = dict(config=config, group=group, members=members, local_base=receipt["local_base"],
                                 local_head=HEADS[project], config_sha256=receipt["config_sha256"],
                                 source_automerge=source_auto)
    return profiles


PROBE = """
import {readFileSync} from 'node:fs';
import json5 from 'json5';
import {getConfig} from './lib/config/defaults.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import platforms from './lib/modules/platform/api.ts';
import {setPlatformApi} from './lib/modules/platform/index.ts';
import {platformScmImpls} from './lib/modules/platform/scm.ts';
import {shouldReuseExistingBranch} from './lib/workers/repository/update/branch/reuse.ts';
const {profiles,cases}=JSON.parse(readFileSync(0,'utf8'));
const expanded={};
for(const [name,p] of Object.entries(profiles)){
  const {config}=await resolveConfigPresets(json5.parse(p.config));
  expanded[name]=mergeChildConfig(getConfig(),config);
  if(expanded[name].rebaseWhen!=='auto') throw Error('unexpected source default auto');
}
const results=[];
for(const c of cases){
  if(c.expected.pending) continue; // native duplicate-pending behavior is a separate ordinary gate
  const f=c.observation,p=profiles[c.project],root=expanded[c.project];
  class InertScm {
    async branchExists(){return true;}
    async isBranchBehindBase(){return c.behind;}
    async isBranchConflicted(){return f.conflicted;}
    async isBranchModified(){return f.branch_modified;}
  }
  platformScmImpls.set('local',InertScm);
  platforms.set('local',{
    isBranchMergeQueueEnabled:async()=>f.merge_queue,
    getBranchForceRebase:async()=>f.force_up_to_date
  });
  setPlatformApi('local');
  const cfg={...root,baseBranch:'main',branchName:p.group.name,
    automerge:p.source_automerge, rebaseWhen:root.rebaseWhen,
    // The original default has no keepUpdatedLabel. The existing pinned
    // positive source spec explicitly configures this label for the scoped
    // keep-updated cases; do not infer that the original root enabled it.
    keepUpdatedLabel:f.keep_updated?'keep-updated':root.keepUpdatedLabel,
    upgrades:p.members.map(m=>({packageFile:m.file,rangeStrategy:'replace'}))};
  const pr={number:7,sourceBranch:p.group.name,state:'open',title:'ordinary scoped local receipt',
            labels:f.keep_updated?[cfg.keepUpdatedLabel]:[]};
  if(f.keep_updated&&!cfg.keepUpdatedLabel) throw Error('missing source label default');
  const result=await shouldReuseExistingBranch(cfg,pr);
  results.push({name:c.name,effective_mode:result.rebaseWhen,reuse:result.reuseExistingBranch});
}
console.log(JSON.stringify({results}));
"""


def source_reference(reference, profiles):
    p = subprocess.run(["node","--permission","--allow-fs-read=.","--input-type=module","-e",PROBE],
        cwd=reference, env={"PATH":os.environ["PATH"],"RENOVATE_X_IGNORE_RE2":"true","LOG_LEVEL":"fatal"},
        input=json.dumps(dict(profiles=profiles,cases=CASES)).encode(),capture_output=True,timeout=60)
    if p.returncode:
        raise ValueError("ordinary pinned source replay failed: " + p.stderr.decode(errors="replace")[:2000])
    actual = load(p.stdout)
    equal(sorted(actual), ["results"])
    require(isinstance(actual["results"], list))
    expected = [dict(name=c["name"],effective_mode=c["expected"]["effective_mode"],reuse=c["action"]!="rebase")
                for c in CASES if not c["expected"]["pending"]]
    equal(actual["results"],expected)
    return len(actual["results"])


def snapshot(profile, case):
    base, head = profile["local_base"], profile["local_head"]
    group = profile["group"]
    return dict(base=base, complete=True, desired=[group],
        open=[dict(number=7,group=group,head=head,bot_owned=True,manually_edited=False)],
        policy=dict(dependencyDashboard=True,automerge=False,sourceAutoRebase=True,prConcurrentLimit=0,prHourlyLimit=0),
        repository_lifecycle_policy=dict(base=base,config=profile["config"],config_sha256=profile["config_sha256"]),
        group_merge_intents=[dict(base=base,group=group["name"],members=profile["members"])],
        created_last_hour=0,
        checks=[dict(number=7,head=head,base=base,behind=case["behind"],required_checks_passed=True,
                     mergeable=not case["observation"]["conflicted"],reviews_satisfied=True,draft=False,
                     rebase_pending=case["expected"]["pending"],source_auto_rebase=case["observation"])])


def evaluate(binary, snapshot):
    p = subprocess.run([str(binary),"lifecycle"],input=json.dumps(snapshot).encode(),env={},
                       capture_output=True,check=True,timeout=20)
    require(not p.stderr)
    return load(p.stdout)


def native(binary, profiles):
    for case in CASES:
        p = profiles[case["project"]]
        req = snapshot(p,case)
        report = evaluate(binary,req)
        item, = report["decisions"]
        equal([item["group"],item["expected_head"],item["action"],item["source_auto_rebase"]],
              [p["group"]["name"],p["local_head"],case["action"],case["expected"]])
        equal(item["merge_intent"],dict(status="disabled_by_trusted_policy",mode="renovo_managed_pr")
              if case["project"]==PI else dict(status="member_opt_out",mode=None))
        legacy = copy.deepcopy(req)
        legacy["policy"].pop("sourceAutoRebase")
        legacy["checks"][0].pop("source_auto_rebase")
        previous, = evaluate(binary,legacy)["decisions"]
        equal(previous["action"],"unchanged")
        require("source_auto_rebase" not in previous)
    return len(CASES)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--reference-root",type=Path,required=True)
    p.add_argument("--source-reference",action="store_true",help="run only fixed mocked upstream source function")
    p.add_argument("--binary",type=Path)
    p.add_argument("--output",type=Path,help="write small source expectation fixture")
    a=p.parse_args()
    profiles=source_inputs(a.reference_root)
    expected=dict(schema=1,source_revision=REVISION,original_fixture_sha256=FIXTURE_SHA,
                  source_files=SOURCE_FILES,heads=HEADS,cases=CASES)
    raw=(json.dumps(expected,ensure_ascii=False,sort_keys=True,separators=(",",":"))+"\n").encode()
    if a.output is not None:
        a.output.write_bytes(raw)
    print(json.dumps(dict(source_only=not a.source_reference and a.binary is None,
        expected_cases=len(CASES),source_reference_cases=source_reference(a.reference_root,profiles) if a.source_reference else 0,
        native_cases=native(a.binary.resolve(),profiles) if a.binary else 0,
        expected_fixture_bytes=len(raw),expected_fixture_sha256=sha(raw),
        actual_remote_operations=0,scoped_synthetic_ledger=True),indent=2))


if __name__=="__main__":
    main()
