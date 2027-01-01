"""Generalize fixed ordinary app Group membership over all six source rosters."""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
from best_practices_oracle import ESLINT, PI, equal
from compare import load, require
from freeze_original_internal_checks import RAW_SHA,SOURCE_SHA,observation_seal

ROOT=Path(__file__).resolve().parents[1]
PRIOR_SHA="b2785bb4dc65a3aee8668e0395d0a213fcb747fb1fdf43a888c29aca042d1131"


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def checked(path,digest,compressed=False):
    raw=path.read_bytes()
    if compressed:raw=gzip.decompress(raw)
    equal(sha(raw),digest);return load(raw)


def boundary(branch):
    members=branch["members"];require(members)
    if any(m["type"]=="lockFileMaintenance" for m in members):
        return "maintenance_worker"
    if any(m["manager"]=="nodenv" or m["dep_type"] in ("packageManager","engines") for m in members):
        return "runtime_tool_graph"
    if any(m["type"]=="replacement" or m["new_name"] is not None or m["new_package_name"] is not None for m in members):
        return "replacement_worker"
    if len({m["manager"]for m in members})>1:
        return "cross_lane"
    if any(m["manager"]!="npm"or m["datasource"]!="npm"for m in members):
        return "non_npm_worker"
    if any(m["lockfile_update"]or m["current_value"]==m["value"] or not m["current_value"]or not m["value"]for m in members):
        return "lock_only_or_unchanged_literal"
    if any(m["dep_type"]not in("dependencies","devDependencies") or m["type"]not in("pin","major","minor","patch")
           or m["digest"]is not None or not m["name"]for m in members):
        return "unsupported_ordinary_shape"
    keys=[(m["file"],m["name"])for m in members]
    if len(keys)!=len(set(keys)):
        return "unsupported_ordinary_shape"
    return None


def group(branch):
    equal(boundary(branch),None)
    return dict(group=dict(name=branch["name"],updates=[dict(dep=dict(current=m["current_value"],datasource="npm",
        file=m["file"],manager="npm",name=m["name"]),next=m["value"])for m in branch["members"]]),
        pending=branch["pending"], members=[dict(kind=m["type"],dep_type=m["dep_type"],release=m["release"],pending=m["pending"],
                                               pending_versions=m["pending_versions"])for m in branch["members"]])


def build():
    original=checked(ROOT/"tests/support/original_complete_tree_cases.json",RAW_SHA)
    source=checked(ROOT/"fixtures/original-complete-tree-source/branch-witness.reference.json.gz",SOURCE_SHA,True)
    prior=checked(ROOT/"src/planner/operations/composite/original_internal_checks_data.json",PRIOR_SHA)
    scopes=[];counts=[];transitions=[]
    for project in (ESLINT,PI):
        fixture=original["projects"][project];receipt=fixture["expected_pin_receipt"];actual=source["results"][project]
        old,=[s for s in prior["scopes"]if s["project"]==project]
        cases={c["name"]:c for c in fixture["cases"]}
        reports={r["scenario"]:r for r in actual["branch_witness"]}
        points=[]
        for scenario in ("common_currents","all_ready","mixed_age"):
            report=reports[scenario]
            obs=observation_seal(cases[scenario]["observed"],receipt["source_base"])
            if scenario=="common_currents":equal(obs,receipt["source_observation_sha256"])
            else:equal(obs,old[scenario+"_observation_sha256"])
            groups=[];held=[]
            for branch in report["branches"]:
                reason=boundary(branch)
                if reason is None:
                    represented=group(branch)
                    require(all(m["pending"]==represented["pending"]for m in represented["members"]))
                    groups.append(represented)
                else:
                    held.append(dict(source_branch=branch["name"],source_pending=branch["pending"],
                                     member_count=len(branch["members"]),reason=reason))
            if scenario!="common_currents":
                for pair in old["pairs"]:
                    current,=[g for g in groups if g["group"]["name"]==pair["group"]["name"]]
                    equal(current["group"],pair["group"])
                    equal(current["pending"],pair[scenario+"_pending"])
            counts.append((project,scenario,len(report["branches"]),len(groups),sum(len(g["members"])for g in groups)))
            points.append(dict(scenario=scenario,observation_sha256=obs,source_branch_count=len(report["branches"]),
                source_pending_count=sum(b["pending"]for b in report["branches"]),
                source_roster_order=[b["name"]for b in report["branches"]],groups=groups,unrepresented=held))
        ready={g["group"]["name"]:g for g in points[1]["groups"]}
        for g in points[2]["groups"]:
            before=ready.get(g["group"]["name"])
            if before and before["group"]!=g["group"]:
                require(not before["pending"]and not g["pending"])
                identity=lambda u:(u["dep"]["file"],u["dep"]["name"],u["dep"]["current"])
                previous={identity(u):u for u in before["group"]["updates"]}
                retained={identity(u):u for u in g["group"]["updates"]}
                removed=sorted(previous.keys()-retained.keys())
                require(removed and retained.keys()<=previous.keys())
                changed=sum(previous[k]["next"]!=u["next"]for k,u in retained.items())
                transitions.append(dict(project=project,source_branch=g["group"]["name"],old_members=len(before["members"]),
                    new_members=len(g["members"]),changed_retained_targets=changed,previous=before["group"],current=g["group"]))
        scopes.append(dict(project=project,source_base=actual["commit"],source_tree=actual["tree"],local_base=receipt["local_base"],
            config_sha256=receipt["config_sha256"],trusted_sha256=receipt["source_trusted_sha256"],scenarios=points))
    equal(sum(c[2]for c in counts),79)
    equal(sum(c[3]for c in counts),38)
    equal(sum(c[4]for c in counts),57)
    equal(sorted((r["project"],r["source_branch"],r["old_members"],r["new_members"])for r in transitions),
        sorted([(ESLINT,"renovate/major-typescript-eslint-monorepo",3,1),(ESLINT,"renovate/major-definitelytyped",2,1),
                (PI,"renovate/npm-non-major-development-dependencies",5,4)]))
    equal(sum(r["changed_retained_targets"] for r in transitions),2)
    return dict(schema=1,source_branch_witness_sha256=SOURCE_SHA,raw_fixture_sha256=RAW_SHA,prior_pairs_sha256=PRIOR_SHA,
                scopes=scopes,membership_transitions=transitions)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--output",type=Path,required=True)
    a=p.parse_args()
    value=build()
    raw=(json.dumps(value,ensure_ascii=False,sort_keys=True,separators=(",",":"))+"\n").encode()
    a.output.write_bytes(raw)
    print(json.dumps(dict(sha256=sha(raw),bytes=len(raw),source_branches=79,represented_branches=38,represented_members=57,
        unrepresented_branches=41,membership_transitions=len(value["membership_transitions"])),indent=2))


if __name__=="__main__":
    main()
