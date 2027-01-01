"""Freeze exact source internal-check Group pairs and typed observation seals.

Derived from already actually measured source branchify witness and full
raw original fixture. No candidate, source worker, registry, or real PR
operation is executed by this compiler.
"""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
from best_practices_oracle import ESLINT, PI, equal
from compare import load, require

ROOT=Path(__file__).resolve().parents[1]
RAW_SHA="4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9"
SOURCE_SHA="271abdbe713514ed28d4726c70045dc576fae1d39f29c0aeacb4596439db7859"


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def ordered(value,keys):
    equal(sorted(value),sorted(keys))
    return {k:value[k]for k in keys}


def tagged(value,fields):
    return ordered(value,("status",*fields))


def observation_seal(raw,source_base):
    # Exact Rust struct/enum serialized field order, independently
    # cross-checked against both prior actual common-current native seals.
    basis=ordered(raw["basis"],("base","config_sha256","manifest_sha256","lock_path","lock_sha256",
                                "rules_sha256","recommended_groups_sha256"))
    basis["base"]=source_base
    rows=[]
    for row in sorted(raw["responses"],key=lambda row:(row["key"]["datasource"],row["key"]["package_name"])):
        key=ordered(row["key"],("datasource","package_name"))
        source=tagged(row["source"],("url",) if row["source"]["status"]=="observed" else ())
        kind=row["response"]["kind"];response=row["response"]["response"]
        if response["status"]=="unobserved":
            typed=tagged(response,())
        else:
            fields=("observed_at","raw_releases") if kind=="action_tags" else ("observed_at","latest","raw_releases")
            typed=tagged(response,fields)
            if "latest" in typed:
                latest=typed["latest"]
                typed["latest"]=tagged(latest,("version",)if latest["status"]=="present" else ())
            release_fields=("version","published","deprecated","source_stable")if kind=="releases" else ("tag","digest","published")
            typed["raw_releases"]=[ordered(r,release_fields)for r in typed["raw_releases"]]
        rows.append(dict(key=key,source=source,response=dict(kind=kind,response=typed)))
    typed=dict(basis=basis,tree_fixture_sha256=raw["tree_fixture_sha256"],origin=raw["origin"],now=raw["now"],responses=rows)
    return sha(json.dumps(typed,ensure_ascii=False,separators=(",",":")).encode())


def group(branch):
    member,=branch["members"]
    require(member["manager"]=="npm" and member["datasource"]=="npm")
    require(member["dep_type"]in("dependencies","devDependencies"))
    require(member["digest"] is None and member["current_value"] and member["value"])
    require(member["type"] in ("major","minor","patch"))
    return dict(name=branch["name"],updates=[dict(dep=dict(current=member["current_value"],datasource="npm",
            file=member["file"],manager="npm",name=member["name"]),next=member["value"])])


def build():
    raw=(ROOT/"tests/support/original_complete_tree_cases.json").read_bytes()
    equal(sha(raw),RAW_SHA);fixture=load(raw)
    source_raw=gzip.decompress((ROOT/"fixtures/original-complete-tree-source/branch-witness.reference.json.gz").read_bytes())
    equal(sha(source_raw),SOURCE_SHA);source=load(source_raw)
    scopes=[]
    for project in (ESLINT,PI):
        original=fixture["projects"][project];receipt=original["expected_pin_receipt"]
        evidence=source["results"][project];cases={c["name"]:c for c in original["cases"]}
        reports={r["scenario"]:r for r in evidence["branch_witness"]}
        equal(observation_seal(cases["common_currents"]["observed"],receipt["source_base"]),receipt["source_observation_sha256"])
        ready=reports["all_ready"];mixed=reports["mixed_age"]
        require(not any(b["pending"] for b in ready["branches"]))
        pending=[b for b in mixed["branches"] if b["pending"]]
        represented=[b for b in pending if len(b["members"])==1 and b["members"][0]["manager"]=="npm"
                     and b["members"][0]["dep_type"]in("dependencies","devDependencies")]
        equal(len(represented),4 if project==ESLINT else 3)
        rows=[]
        for b in represented:
            r,=[r for r in ready["branches"]if r["name"]==b["name"]]
            equal(group(r),group(b))
            equal(r["pending"],False);equal(b["pending"],True)
            equal(r["members"][0]["pending"],False);equal(b["members"][0]["pending"],True)
            rows.append(dict(group=group(b),all_ready_pending=False,mixed_age_pending=True))
        unrepresented=[b["name"]for b in pending if b not in represented]
        scopes.append(dict(project=project,source_base=evidence["commit"],source_tree=evidence["tree"],local_base=receipt["local_base"],
           config_sha256=receipt["config_sha256"],trusted_sha256=receipt["source_trusted_sha256"],
           all_ready_observation_sha256=observation_seal(cases["all_ready"]["observed"],receipt["source_base"]),
           mixed_age_observation_sha256=observation_seal(cases["mixed_age"]["observed"],receipt["source_base"]),
           source_branch_count=len(ready["branches"]),mixed_source_pending_count=len(pending),
           unrepresented_pending_branches=unrepresented,pairs=rows))
    equal(sum(s["mixed_source_pending_count"]for s in scopes),12)
    equal(sum(len(s["pairs"])for s in scopes),7)
    return dict(schema=1,raw_fixture_sha256=RAW_SHA,source_branch_witness_sha256=SOURCE_SHA,scopes=scopes)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--output",type=Path,required=True)
    a=p.parse_args()
    value=build()
    raw=(json.dumps(value,ensure_ascii=False,sort_keys=True,separators=(",",":"))+"\n").encode()
    a.output.write_bytes(raw)
    print(json.dumps(dict(sha256=sha(raw),bytes=len(raw),scopes=[dict(project=s["project"],ready=s["all_ready_observation_sha256"],
        mixed=s["mixed_age_observation_sha256"],represented=len(s["pairs"]),source_pending=s["mixed_source_pending_count"])for s in value["scopes"]]),indent=2))


if __name__=="__main__":
    main()
