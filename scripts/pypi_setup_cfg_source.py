"""Pinned source-only ordinary setup.cfg exact dependency metadata; no Python execution."""
import argparse
from copy import deepcopy
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from github_release_literal_source import NODE_SHA, sha
from groups_oracle import verify
import pypi_project_source as base

SPECS = {
    "lib/modules/manager/setup-cfg/extract.ts": "29d4608077edfeaafc25982f2c23bec50b4177f6bcfbbf6346e99f6b7aafe949",
    "lib/modules/manager/setup-cfg/index.ts": "9ef4f0bd51051e9576453f10a177ed4f52222d78d8703e88705002152081d978",
    "lib/modules/manager/setup-cfg/extract.spec.ts": "78ffe231549d5dfd9a7cb3dc801314001b32055ee4cb67203b23208b873b129e",
}

def manifest(pins, newline=True):
    lines = ["[options]", "install_requires =",
             *(f'    {p["packageName"]}=={p["current"]}' for p in pins)]
    return "\n".join(lines) + ("\n" if newline else "")

def inputs():
    for case in [*base.cases(), *base.multiple_cases()]:
        if case["manager"] != "pipenv":
            continue
        case.update(label=("paired:" if "pins" in case else "single:") + case["label"].replace(":pipenv", ":setup-cfg"),
                    manager="setup-cfg", packageFile="setup.cfg",
                    manifest=manifest(case.get("pins", [case]), case["manifest"].endswith("\n")))
        yield case

def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    for path, digest in {**base.SPECS, **SPECS}.items():
        require(sha((root / path).read_bytes()) == digest)
    originals = base.projects(root)
    compact = {k: base.project(v) for k,v in originals.items()}
    cases = list(inputs())
    probe = base.PROBE.replace("const managers={pip_requirements,pep621,pipenv};",
        'const managers={pip_requirements,pep621,pipenv,"setup-cfg":setup_cfg};')
    probe = probe.replace("import {reset} from", "import {extractPackageFile as setup_cfg} from './lib/modules/manager/setup-cfg/extract.ts';\nimport {reset} from")
    require(probe != base.PROBE)
    with TemporaryDirectory(prefix="renovo-pypi-setup-cfg-") as home:
        for index in range(len(cases)):
            (Path(home) / str(index)).mkdir()
        p = subprocess.run([node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
                f"--allow-fs-write={home}", "--input-type=module", "-e", probe],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME":home,
                "RENOVATE_X_IGNORE_RE2":"true","LOG_LEVEL":"fatal"},
            input=json.dumps(dict(registry=base.REGISTRY, originals=originals, projects=compact, cases=cases)).encode(),
            capture_output=True, timeout=120)
    if p.returncode:
        raise ValueError(p.stderr.decode(errors="replace")[-1800:])
    observed = load(p.stdout)
    previous = base.single_receipt()
    require(compact == previous["projects"] and observed["catalogs"] == previous["observed"]["catalogs"])
    require(len(observed["rows"]) == len(cases) == 10 and observed["requests"] == 30)
    for case, row in zip(cases, observed["rows"], strict=True):
        require(case["label"] == row["label"])
        pins = deepcopy(case.get("pins", [case]))
        paired = "pins" in case
        first = row["first"] if paired else [row["first"]]
        fresh = row["replan"] if paired else [row["replan"]]
        edits = []
        for index, (pin, a, b) in enumerate(zip(pins, first, fresh, strict=True)):
            if paired:
                require(a["depIndex"] == b["depIndex"] == index)
            version = base.check_pin(pin, a, b, observed["catalogs"])
            if version != pin["current"]:
                pin["current"] = version
                edits.append(dict(depIndex=index, after=manifest(pins, case["manifest"].endswith("\n"))))
        require(row["after"] == manifest(pins, case["manifest"].endswith("\n")))
        if paired:
            require(edits == row["edits"])
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, registry=base.REGISTRY,
                upstream_specs_sha256=SPECS, upstream_projects_sha256=base.FIXTURES,
                single_pin_sha256=base.SINGLE_SHA, cases=cases, observed={k:v for k,v in observed.items() if k != "catalogs"},
                live_registry=False, project_code=False, tool_execution=False, stage=False)

def main():
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--reference-root",type=Path,required=True)
    cli.add_argument("--node",type=Path,required=True)
    mode=cli.add_mutually_exclusive_group(required=True)
    mode.add_argument("--output",type=Path)
    mode.add_argument("--verify",type=Path)
    a=cli.parse_args()
    result=capture(a.reference_root.resolve(), a.node.resolve())
    raw=(json.dumps(result,sort_keys=True,indent=2)+"\n").encode()
    if a.verify:
        require(a.verify.read_bytes()==raw)
    else:
        with a.output.open("xb") as out:
            out.write(raw)
    print(json.dumps(dict(sha256=sha(raw), manifests=10, requests=30)))

if __name__=="__main__":
    main()
