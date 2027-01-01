"""Build only native dashboard source input facts, never rendered answers."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
from best_practices_oracle import ESLINT, PI, equal
from compare import load, require

ROOT=Path(__file__).resolve().parents[1]
SOURCE_SHA="14749012d409b75ac580a1428b2600a7fdd5a38998bbd7980a1fc583093a35fb"
LOCAL={ESLINT:"70283b74d66f9d9255af58ba76c19005acaed634",
       PI:"4a91672b3b07f620b6cc79bcb78150617f0560d9386833b7337480192ea0e9ec"}


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def inputs():
    raw=(ROOT/"fixtures/original-complete-tree-source/dashboard-metadata.reference.json").read_bytes()
    equal(sha(raw),SOURCE_SHA)
    source=load(raw)
    points=[]
    for project,scenario,observed,meta in [
        (ESLINT,"common_currents",source["source_observations"][ESLINT],source["common"][ESLINT]),
        (PI,"common_currents",source["source_observations"][PI],source["common"][PI]),
        (ESLINT,"historical_compare_versions_6_1_0",source["historical_observation_sha256"],source["historical"]),
    ]:
        cfg=copy.deepcopy(meta["config"])
        # Header/footer are actual literal raw config here. The measured
        # compiled text remains independent reference, not native input.
        equal(cfg.pop("header"),cfg["header_raw"] or "")
        equal(cfg.pop("footer"),cfg["footer_raw"] or "")
        equal(cfg["osv_summary"],"none")
        require(not meta["source_branch_results_observed"] and not meta["security_section_executed"])
        points.append(dict(project=project,scenario=scenario,local_base=LOCAL[project],
            source_observation_sha256=observed,config=cfg,branches=meta["branches"],
            package_files=meta["package_files"],
            warning_section_present=bool(meta["dependency_warnings_markdown"]),
            abandoned_section_present=bool(meta["abandoned_markdown"])))
    equal([len(p["branches"])for p in points],[3,4,4])
    equal([sum(len(f["deps"])for f in p["package_files"])for p in points],[20,30,20])
    # Native input never includes measured expected rendered output.
    return dict(schema=1,actual_metadata_sha256=SOURCE_SHA,points=points)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--output",type=Path,required=True)
    a=p.parse_args()
    raw=(json.dumps(inputs(),ensure_ascii=False,sort_keys=True,separators=(",",":"))+"\n").encode()
    a.output.write_bytes(raw)
    print(json.dumps(dict(bytes=len(raw),sha256=sha(raw)),indent=2))


if __name__=="__main__":
    main()
