"""Combine actual source presentation witnesses with exact prior source Groups.

This compiler for the finite readonly history table uses only fixed local
witness bytes. It never accepts arbitrary caller recreateClosed/title flags,
derives live metadata, creates a PR or conflates different source observations.
The historical and common-current source observations remain distinct.
"""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
from best_practices_oracle import ESLINT, PI, equal
from compare import REVISION, load, require
from original_pi_lifecycle_operations import SOURCE_SHA as BRANCH_SHA

ROOT = Path(__file__).resolve().parents[1]
RAW_SHA = "4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9"
HISTORICAL_SOURCE_SHA = "c933b53986a39e3e7d356aea8fa77796528bac1c40fcc5c5097e218acf92ad53"
HISTORICAL_PRESENTATION_SHA = "ed48f207d95af8201f8cb5849bf9777d5b651c59deec408a738d321729697dc3"


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def checked_json(path, digest, *, compressed=False):
    raw = path.read_bytes()
    if compressed:
        raw=gzip.decompress(raw)
    equal(sha(raw),digest)
    return load(raw)


def represented_group(branch):
    """No maintenance/digest-failure/replacement fake Group. For common
    mixed the synthetic source digest is retained only in its own exact
    source-observation ledger, never used as an actual local digest."""
    updates=[]
    for member in branch["members"]:
        if member["manager"]=="npm" and member["type"] in ("pin","major"):
            require(member["digest"] is None and member["value"] is not None)
            target=member["value"]
        elif (branch["name"]=="renovate/pin-dependencies" and member["manager"]=="github-actions"
              and member["name"]=="actions/checkout" and member["type"]=="pinDigest"):
            equal([member["current_value"],member["value"],member["digest"]],
                  ["v1","v1","4872ff9c7d0242e5bcaff23042860de7b90a9c5f"])
            target=member["digest"]
        else:
            return None
        updates.append(dict(dep=dict(file=member["file"], manager=member["manager"],
                           datasource=member["datasource"], name=member["name"],current=member["current_value"]),
                           next=target))
    return dict(name=branch["name"],updates=updates)


def presentation(row, branch, observation, metadata_sha, local_base):
    equal(row["source_branch"],branch["name"])
    equal(len(row["members"]),len(branch["members"]))
    group=represented_group(branch)
    known=(
        isinstance(row["pr_title"],str) and bool(row["pr_title"])
        and isinstance(row["base_branch"],str) and bool(row["base_branch"])
        and isinstance(row["branch_prefix"],str) and bool(row["branch_prefix"])
        and isinstance(row["branch_prefix_old"],str)
        and isinstance(row["recreate_closed"],bool)
    )
    if group is None or not known:
        return None
    prefix,old=row["branch_prefix"],row["branch_prefix_old"]
    require(row["source_branch"].startswith(prefix))
    old_branch=None if prefix==old else old+row["source_branch"][len(prefix):]
    return dict(source_observation_sha256=observation,source_presentation_sha256=metadata_sha,
                local_base=local_base,group=group,branch=row["source_branch"],target_branch=row["base_branch"],
                pr_title=row["pr_title"],old_branch=old_branch,recreate_closed=row["recreate_closed"])


def build(common, common_sha):
    frozen=checked_json(ROOT/"tests/support/original_complete_tree_cases.json",RAW_SHA)
    branch_source=checked_json(ROOT/"fixtures/original-complete-tree-source/branch-witness.reference.json.gz",BRANCH_SHA,compressed=True)
    entries=[]
    all_rows=[]
    common_projects=()
    if common is not None:
        require(common_sha is not None)
        common_doc=checked_json(common,common_sha)
        equal(common_doc["revision"],REVISION)
        equal(sorted(common_doc["projects"]),sorted([ESLINT,PI]))
        common_projects=(ESLINT,PI)
    else:
        equal(common_sha,None)
    for project in common_projects:
        s=branch_source["results"][project]; history=common_doc["projects"][project]
        equal([history["commit"],history["tree"]],[s["commit"],s["tree"]])
        source,=[x for x in s["branch_witness"] if x["scenario"]=="common_currents"]
        receipt=frozen["projects"][project]["expected_pin_receipt"]
        equal([receipt["source_base"],receipt["source_tree"]],[s["commit"],s["tree"]])
        for row,branch in zip(history["branches"],source["branches"],strict=True):
            item=presentation(row,branch,receipt["source_observation_sha256"],common_sha,receipt["local_base"])
            if item is not None:
                entries.append(item)
            all_rows.append(dict(project=project,source_observation_sha256=receipt["source_observation_sha256"],
                                 metadata_sha256=common_sha,branch_history=row,represented=item is not None))
    historical_source=checked_json(ROOT/"fixtures/original-complete-tree-source/historical-eslint-compare-versions.reference.json.gz",HISTORICAL_SOURCE_SHA,compressed=True)
    historical_meta=checked_json(ROOT/"fixtures/original-complete-tree-source/historical-eslint-compare-versions-branch-history.reference.json",HISTORICAL_PRESENTATION_SHA)
    equal(historical_meta["revision"],REVISION)
    equal([historical_meta["source_commit"],historical_meta["source_tree"]],[historical_source["source_commit"],historical_source["source_tree"]])
    equal(historical_meta["historical_witness_sha256"],HISTORICAL_SOURCE_SHA)
    branch,=[b for b in historical_source["source_report"]["branches"] if b["name"]==historical_meta["source_branch_history"]["source_branch"]]
    historical_local=frozen["projects"][ESLINT]["expected_pin_receipt"]["local_base"]
    item=presentation(historical_meta["source_branch_history"],branch,historical_meta["source_observation_sha256"],
                      HISTORICAL_PRESENTATION_SHA,historical_local)
    require(item is not None)
    entries.append(item)
    all_rows.append(dict(project=ESLINT,source_observation_sha256=historical_meta["source_observation_sha256"],
                         metadata_sha256=HISTORICAL_PRESENTATION_SHA,branch_history=historical_meta["source_branch_history"],represented=True))
    equal(len(all_rows),8 if common is not None else 1)
    # The actual historical typed local component is the non-recreate
    # independently observed singleton; common metadata stays source-scoped.
    equal(item["recreate_closed"],False)
    return dict(schema=1,revision=REVISION,common_presentation_sha256=common_sha,
                historical_presentation_sha256=HISTORICAL_PRESENTATION_SHA,original_fixture_sha256=RAW_SHA,
                branch_witness_sha256=BRANCH_SHA,historical_witness_sha256=HISTORICAL_SOURCE_SHA,
                source_rows=all_rows,entries=entries)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--common-history",type=Path)
    p.add_argument("--common-history-sha")
    p.add_argument("--output",type=Path,required=True)
    a=p.parse_args()
    value=build(a.common_history,a.common_history_sha)
    raw=(json.dumps(value,ensure_ascii=False,sort_keys=True,separators=(",",":"))+"\n").encode()
    a.output.write_bytes(raw)
    print(json.dumps(dict(bytes=len(raw),sha256=sha(raw),source_rows=len(value["source_rows"]),
                          represented=len(value["entries"]),source_only=True),indent=2))


if __name__=="__main__":
    main()
