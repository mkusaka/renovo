"""Compare the fixed Home Assistant manifest source receipt to normal CLI edits."""
import argparse
import json
from pathlib import Path
from compare import REVISION, load, require
from github_release_literal_native import sha
from pypi_project_source import projects, single_receipt
from pypi_project_native import cycle, inventory, pair_cycle, pair_request, request

REFERENCE = Path(__file__).resolve().parents[1] / "fixtures/pypi-homeassistant.reference.json"
SOURCE_SHA = "11b3ecf2807e3c9cd4c6bf1e6bf95b775658a9aab60f2085a0f7c428a882d422"

def compare(binary, previous, root):
    raw = REFERENCE.read_bytes()
    require(sha(raw) == SOURCE_SHA)
    data = load(raw)
    single = single_receipt()
    require(data["revision"] == REVISION and data["single_pin_sha256"] == sha(
        REFERENCE.with_name("pypi-project.reference.json").read_bytes()))
    require(not any(data[k] for k in ("live_registry", "project_code", "tool_execution", "stage")))
    require(data["observed"]["requests"] == 30)
    full = projects(root)
    inventories = {}
    if previous:
        for key, body in full.items():
            old=inventory(previous,body)
            require(inventory(binary,body)==old)
            inventories[key]=old
    rows=[]
    commands=legacy=0
    for case, source in zip(data["cases"], data["observed"]["rows"],strict=True):
        require(case["label"]==source["label"])
        if "pins" in case:
            actual=pair_cycle(binary,case,pair_request(single,case,bodies=single["projects"]),source)
            require(pair_cycle(binary,case,pair_request(single,case,bodies=full),source)==actual)
            if previous:
                old=pair_cycle(previous,case,pair_request(single,case,inventory=inventories))
                require(pair_cycle(binary,case,pair_request(single,case,inventory=inventories))==old)
                legacy += 2*len(old["stdout_sha256"])
            pending=sum(len(d["updates"]) for d in source["replan"])
        else:
            key=case["project"]
            actual=cycle(binary,case,request(single,case,body=single["projects"][key]))
            require(cycle(binary,case,request(single,case,body=full[key]))==actual)
            ready=[u["version"] for u in source["first"]["updates"] if not u["pending"]]
            require(ready==([] if actual["selected"] is None else [actual["selected"]]))
            require(actual["after"]==source["after"])
            require(source["replan"]["currentVersion"]==(actual["selected"] or case["current"]))
            require(all(u["pending"] for u in source["replan"]["updates"]))
            if previous:
                labels=inventories[key]["labels"]
                old=cycle(previous,case,request(single,case,labels=labels))
                require(cycle(binary,case,request(single,case,labels=labels))==old)
                legacy += 2*len(old["stdout_sha256"])
            pending=len(source["replan"]["updates"])
        commands+=len(actual["stdout_sha256"])
        rows.append(dict(label=case["label"], result=actual, pending=pending))
    require(len(rows)==10 and commands==34)
    return dict(schema=1,revision=REVISION,source_sha256=SOURCE_SHA,binary_sha256=sha(binary.read_bytes()),
                legacy_binary_sha256=sha(previous.read_bytes()) if previous else None,
                compact_commands=commands, full_commands=commands, legacy_commands=legacy,
                inventory_commands=2*len(inventories),rows=rows,live_registry=False,tool_execution=False,stage=False)

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--reference-root",required=True,type=Path)
    p.add_argument("--binary",required=True,type=Path)
    p.add_argument("--legacy-binary",type=Path)
    a=p.parse_args()
    print(json.dumps(compare(a.binary.resolve(strict=True),a.legacy_binary.resolve(strict=True) if a.legacy_binary else None,
                             a.reference_root.resolve(strict=True)),indent=2))
if __name__=="__main__":
    main()
