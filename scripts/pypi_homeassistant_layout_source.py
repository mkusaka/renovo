"""Pinned source-only ordinary Home Assistant ordinary manifest layouts and inert metadata metadata; no Python execution."""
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
    "lib/modules/manager/homeassistant-manifest/extract.ts": "bd1039f4b2886c06532c0a2fb84ad88094d25b8a5e1a7f55eedee805205c666b",
    "lib/modules/manager/homeassistant-manifest/index.ts": "c1a73ac978eb377c335cdc2b98b91bfb2ebdb4aecc5a0ff548af761e3c899b36",
    "lib/modules/manager/homeassistant-manifest/extract.spec.ts": "0e23fbbe460b7899c5d63e03f0ae96e9002a13cbfa56189998894de83b15a7fb",
    "lib/modules/manager/homeassistant-manifest/schema.ts": "620882731ff25730e56606f4195febd70bcd36815e21f6da444a115f96df0ff0",
}

def manifest(pins, layout):
    data = {"domain": "example", "name": "Example Integration",
            "requirements": [f'{p["packageName"]}=={p["current"]}' for p in pins]}
    if layout == "compact":
        return json.dumps(data,separators=(",",":"))
    if layout == "ordered":
        data = {"requirements": data["requirements"], "name":data["name"],"domain":data["domain"]}
        return json.dumps(data,indent=2)+"\n"
    if layout == "crlf":
        return (json.dumps(data,indent=2)+"\n").replace("\n","\r\n")
    if layout == "metadata":
        data.update(version="1.0.0",documentation="https://example.invalid/integration",
                    dependencies=[],codeowners=[])
        return json.dumps(data,indent=2)+"\n"
    require(layout == "mixed")
    data = {"name":data["name"],"requirements":data["requirements"],"domain":data["domain"],
            "version":"1.0.0","dependencies":["inert_component"]}
    return json.dumps(data,separators=(",",":"))+"\n"

def inputs():
    layouts = ("compact","ordered","crlf","metadata","mixed")
    for index, case in enumerate(c for c in [*base.cases(), *base.multiple_cases()] if c["manager"] == "pipenv"):
        layout=layouts[index%5]
        path=("manifest.json" if index%2==0 else "custom_components/example/manifest.json")
        case.update(label=("paired:" if "pins" in case else "single:")+case["label"].replace(":pipenv",":homeassistant-layout")+":"+layout,
                    manager="homeassistant-manifest",packageFile=path,layout=layout,
                    manifest=manifest(case.get("pins",[case]),layout))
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
        'const managers={pip_requirements,pep621,pipenv,"homeassistant-manifest":homeassistant_manifest};')
    probe = probe.replace("import {reset} from", "import {extractPackageFile as homeassistant_manifest} from './lib/modules/manager/homeassistant-manifest/extract.ts';\nimport {reset} from")
    require(probe != base.PROBE)
    with TemporaryDirectory(prefix="renovo-pypi-homeassistant-manifest-") as home:
        for index in range(len(cases)):
            (Path(home) / str(index) / "custom_components/example").mkdir(parents=True)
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
                edits.append(dict(depIndex=index, after=manifest(pins,case["layout"])))
        require(row["after"] == manifest(pins,case["layout"]))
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
