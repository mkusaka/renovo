"""Mixed asdf source lookups in one real .tool-versions text buffer.

Only the fixed Node distribution fixture and synthetic GitHub adapter pages
supply releases. No registry, Git write, runtime installation or asdf process.
"""
import argparse
from itertools import combinations
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from github_release_literal_source import (
    NODE_SHA, NOW, SEED, SEED_SPEC, SPECS as GITHUB_SPECS, expected_raw, sha,
)
from groups_oracle import verify
from node_literal_index_native import SOURCE as NODE_REFERENCE, SOURCE_SHA as NODE_REFERENCE_SHA
from original_node_index_source import FIXTURE, INDEX, INDEX_SHA, REGISTRY

MANAGER_SPEC = "lib/modules/manager/asdf/extract.spec.ts"
SPECS = {
    MANAGER_SPEC: "32f7a942aea8dffd46a380ecfdbfa8967713d8ec0e0992ff902df778bedf79ff",
    "lib/modules/manager/asdf/upgradeable-tooling.ts":
        "4616549a391b62d2cc14d5f92a8879fdfe33b0ebe248396b632c3217bdcfaa01",
    SEED_SPEC: GITHUB_SPECS[SEED_SPEC],
    INDEX: INDEX_SHA,
}
FILE = ".tool-versions"
BASE = Path(__file__).resolve().parents[1] / "fixtures/asdf-mixed-releases.reference.json"
BASE_SHA = "568705952d864b80a3f257827e17d9b344d1665c1337660cf102d7700ce8c143"
TOOLS = {
    "terraform": ("hashicorp/terraform", "1.3.3"),
    "terragrunt": ("gruntwork-io/terragrunt", "0.43.2"),
}
PROFILES = (
    ("stable", ("nodejs", "terraform", "terragrunt"), "14.15.0", "stable", "stable"),
    ("mixed", ("terraform", "terragrunt", "nodejs"), "16.0.0", "flagged", "stable"),
    ("allow", ("terragrunt", "nodejs", "terraform"), "14.15.0", "flagged", "flagged"),
    ("age", ("nodejs", "terragrunt", "terraform"), "14.15.0", "flagged", "young"),
)

PROBE = r"""
import {readFileSync,writeFileSync} from 'node:fs';
import {mock} from 'node:test';
import {Settings} from 'luxon';
import {init} from './lib/logger/index.ts';
import {getConfig} from './lib/config/defaults.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getManagerConfig,applyDatasourceDefaultConfig} from './lib/config/index.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {NodeReleases} from './lib/modules/datasource/node-version/schema.ts';
import {extractPackageFile} from './lib/modules/manager/asdf/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {adapter} from './lib/util/github/graphql/query-adapters/releases-query-adapter.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';
const {now,registry,index,packageFile,cases}=JSON.parse(readFileSync(0,'utf8'));
Settings.defaultZone='utc';
Settings.now=()=>now*1000;
mock.timers.enable({apis:['Date'],now:now*1000});
await init();
GlobalConfig.set({localDir:process.env.HOME});
const manager='asdf';
const path=process.env.HOME+'/'+packageFile;
const node=getDatasourceFor('node-version'), github=getDatasourceFor('github-releases');
const getNode=node.getReleases.bind(node), getGitHub=github.getReleases.bind(github);
const rows=[];
let pages=0;
async function cycle(c,text) {
  const extracted=await extractPackageFile(text);
  if(extracted?.deps?.length!==(c.tools?.length??3)) throw Error('unexpected asdf declaration count');
  const receipts={},lookups=[];
  for(const [depIndex,dep] of extracted.deps.entries()) {
    reset();
    normalizeDepNames(dep);
    const {depName,packageName,datasource,currentValue}=dep;
    if(dep.skipReason||receipts[packageName]) throw Error('missing or ambiguous asdf identity');
    const requests=[],responses=[],caches=[];
    node.cached=async(opts,fn)=>{
      if(opts.key!==registry||opts.fallback!==true||caches.length) throw Error('wrong index cache');
      caches.push(opts.key);
      return await fn({});
    };
    node.http.getJson=async(url,opts,schema)=>{
      if(String(url)!==registry+'/index.json'||schema!==NodeReleases||requests.length)
        throw Error('unexpected Node request');
      requests.push({packageName,url:String(url)});
      return {body:schema.parse(JSON.parse(index))};
    };
    node.getReleases=async cfg=>{
      if(packageName!=='node'||cfg.packageName!=='node'||cfg.registryUrl!==registry)
        throw Error('unexpected Node package');
      const response=await getNode(cfg);
      responses.push(structuredClone(response));
      return response;
    };
    github.http.postJson=async(url,opts)=>{
      const {owner,name,cursor,count}=opts.body.variables;
      if(url!=='/graphql'||opts.repository!==packageName||owner+'/'+name!==packageName||
         cursor!==null||count!==100||opts.readOnly!==true||opts.body.query!==adapter.query||
         requests.length||!c.pages[packageName]) throw Error('unexpected release query');
      requests.push({packageName,cursor,count});
      const payload={nodes:structuredClone(c.pages[packageName])};
      return {body:{data:{repository:{isPrivate:false,payload}}}};
    };
    github.getReleases=async cfg=>{
      if(!c.pages[packageName]||cfg.packageName!==packageName||cfg.registryUrl!=='https://github.com')
        throw Error('unexpected release package');
      const response=await getGitHub(cfg);
      responses.push(structuredClone(response));
      return response;
    };
    const cfg=applyDatasourceDefaultConfig({...getManagerConfig(getConfig(),manager),
      ...dep,...c.config,manager,packageFile,pinDigests:false});
    const {val,err}=(await lookupUpdates(cfg)).unwrap();
    if(err||!val||val.skipReason||val.warnings.length||requests.length!==1||responses.length!==1||
       caches.length!==(datasource==='node-version'?1:0)) throw Error('unobserved asdf lookup '+packageName);
    pages++;
    receipts[packageName]={query:requests[0],raw:responses[0]};
    const observed={depIndex,depName,packageName,datasource,currentValue,currentVersion:val.currentVersion,
      versioning:val.versioning,extractVersion:cfg.extractVersion,ignoreUnstable:cfg.ignoreUnstable,
      updates:val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType,
        published:u.releaseTimestamp,pending:u.pendingChecks??false,waiting:u.pendingVersions??[]}))};
    lookups.push({observed,cfg,ready:val.updates.filter(u=>!u.pendingChecks)});
  }
  return {receipts,lookups,observed:lookups.map(l=>l.observed)};
}
for(const c of cases){
  let text=c.manifest;
  writeFileSync(path,text);
  const first=await cycle(c,text);
  const edits=[];
  for(const {observed,cfg,ready} of first.lookups) {
    if(ready.length!==1) throw Error('expected one ready edit '+c.label+' '+JSON.stringify(observed));
    const depIndex=observed.depIndex;
    text=await doAutoReplace({...cfg,...ready[0],depIndex},text,false);
    if(typeof text!=='string'||readFileSync(path,'utf8')!==text)
      throw Error('missing local asdf edit '+c.label);
    edits.push(text);
  }
  const second=await cycle(c,text);
  if(second.lookups.some(l=>l.ready.length)||
     JSON.stringify(first.receipts)!==JSON.stringify(second.receipts))
    throw Error('changed asdf source data or another ready update');
  rows.push({label:c.label,source:first.receipts,first:first.observed,edits,replan:second.observed});
}
console.log(JSON.stringify({pages,rows}));
"""


def release_page(current, profile):
    base, patch = current.rsplit(".", 1)
    rows = []
    for offset in (4, 3, 2, 1, 0):
        version = ("" if offset == 4 else "v") + base + "." + str(int(patch) + offset)
        day = 30 if offset == 2 and profile == "young" else 24 + offset
        rows.append(dict(SEED, id=123 + offset, version=version,
                         releaseTimestamp=f"2024-09-{day}T00:00:00Z",
                         isDraft=offset == 3, isPrerelease=offset == 2 and profile == "flagged"))
    return rows


def cases():
    for label, order, node, terraform, terragrunt in PROFILES:
        config = dict(groupName="tool versions", separateMajorMinor=False)
        if label == "allow":
            config.update(ignoreUnstable=False)
        if label == "age":
            config.update(minimumReleaseAge="3 days", minimumReleaseAgeBuffer="30 minutes")
        lines = dict(nodejs=f"nodejs {node} # Node.js",
                     terraform="terraform   1.3.3",
                     terragrunt="terragrunt 0.43.2 # 共有")
        manifest = "# Tools\n" + "\n".join(lines[t] for t in order)
        if label != "mixed":
            manifest += "\n"
        pages = {}
        for tool, profile in (("terraform", terraform), ("terragrunt", terragrunt)):
            repo, current = TOOLS[tool]
            pages[repo] = release_page(current, profile)
        yield dict(label=label, manifest=manifest, config=config, pages=pages)


def check(inputs, report, node_catalog):
    require(len(inputs) == len(report["rows"]) == 4 and report["pages"] == 24)
    for case, row, profile in zip(inputs, report["rows"], PROFILES, strict=True):
        label, order, _, _, _ = profile
        require(row["label"] == case["label"] == label)
        source = {repo: expected_raw(repo, nodes) for repo, nodes in case["pages"].items()}
        source["node"] = dict(query=dict(packageName="node", url=REGISTRY + "/index.json"),
                              raw=node_catalog)
        require(row["source"] == source)
        text = case["manifest"]
        pending = []
        for i, (tool, before, after, edited) in enumerate(
            zip(order, row["first"], row["replan"], row["edits"], strict=True)
        ):
            is_node = tool == "nodejs"
            package = "node" if is_node else TOOLS[tool][0]
            datasource = "node-version" if is_node else "github-releases"
            for dep in (before, after):
                require(dep["depIndex"] == i and dep["packageName"] == package)
                require(dep["depName"] == ("node" if is_node else tool))
                require(dep["datasource"] == datasource)
                require(dep["versioning"] == ("node" if is_node else "semver-coerced"))
                require(dep["ignoreUnstable"] is case["config"].get("ignoreUnstable", True))
                if not is_node:
                    require(dep["extractVersion"] == r"^v(?<version>\S+)")
            ready, = before["updates"]
            require(not ready["pending"] and ready["value"] == after["currentValue"])
            require(ready["version"] == after["currentVersion"])
            require(text.count(before["currentValue"]) == 1)
            text = text.replace(before["currentValue"], ready["value"])
            require(text == edited)
            require(all(u["pending"] for u in after["updates"]))
            require(ready["waiting"] == [u["version"] for u in after["updates"]])
            pending.extend(u["version"] for u in after["updates"])
            for update in before["updates"] + after["updates"]:
                expected = update["version"] if is_node else "v" + update["version"]
                release, = (r for r in source[package]["raw"]["releases"] if r["version"] == expected)
                require(update["published"] == release["releaseTimestamp"])
        require(pending == (["0.43.4"] if label == "age" else []))


def project_text(text, positions):
    """Keep exact selected rows, preserving the source's final-newline convention."""
    header, *rows = text.splitlines()
    require(header == "# Tools" and len(rows) == 3)
    return "\n".join([header, *(rows[i] for i in positions)]) + ("\n" if text.endswith("\n") else "")


def subsets_from(record):
    """Each subset gets only its own pages and its own original order.

    The projected observations are independent expectations. The source
    worker must still extract, look up, edit and re-read each subset.
    """
    for case, row, profile in zip(record["cases"], record["observed"]["rows"], PROFILES, strict=True):
        label, order, *_ = profile
        for count in (1, 2):
            for positions in combinations(range(3), count):
                tools = [order[i] for i in positions]
                key = label + ":" + "+".join(tools)
                packages = [row["first"][i]["packageName"] for i in positions]
                pages = {pkg: case["pages"][pkg] for pkg in packages if pkg != "node"}
                manifest = project_text(case["manifest"], positions)
                request = dict(label=key, profile=label, tools=tools, manifest=manifest,
                               config=case["config"], pages=pages)
                expected = dict(label=key, source={pkg: row["source"][pkg] for pkg in packages},
                                edits=[project_text(row["edits"][i], positions) for i in positions])
                for phase in ("first", "replan"):
                    expected[phase] = [dict(row[phase][i], depIndex=j)
                                       for j, i in enumerate(positions)]
                yield request, expected


def capture(root, node, *, subsets=False):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    for path, digest in SPECS.items():
        require(sha((root / path).read_bytes()) == digest)
    spec = (root / MANAGER_SPEC).read_text().splitlines()
    require(all(f"{tool} {current}" in spec for tool, (_, current) in TOOLS.items()))
    previous = NODE_REFERENCE.read_bytes()
    require(sha(previous) == NODE_REFERENCE_SHA)
    node_catalog = load(previous)["observed"]["source"][FIXTURE]
    index = (root / INDEX).read_text()
    inputs = list(cases())
    if subsets:
        frozen = BASE.read_bytes()
        require(sha(frozen) == BASE_SHA)
        base = load(frozen)
        require(base["cases"] == inputs and base["revision"] == REVISION and base["now"] == NOW)
        require(base["node_index"] == dict(registry_url=REGISTRY, body=index))
        check(inputs, base["observed"], node_catalog)
        pairs = list(subsets_from(base))
        inputs = [request for request, _ in pairs]
        expected = [wanted for _, wanted in pairs]
        require(len(inputs) == len({c["label"] for c in inputs}) == 24)
        require(sum(len(c["tools"]) for c in inputs) == 36)
    payload = dict(now=NOW, registry=REGISTRY, index=index, packageFile=FILE, cases=inputs)
    with TemporaryDirectory(prefix="renovo-asdf-mixed-source-") as home:
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             f"--allow-fs-write={home}", "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                           "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(payload).encode(), capture_output=True, timeout=120)
    if run.returncode:
        raise ValueError(run.stderr.decode(errors="replace")[-1800:])
    report = load(run.stdout)
    try:
        if subsets:
            require(report["pages"] == 72 and len(report["rows"]) == len(expected))
            for actual, wanted in zip(report["rows"], expected, strict=True):
                require(actual == wanted)
        else:
            check(inputs, report, node_catalog)
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(report)) from exc
    extra = dict(full_manifest_sha256=BASE_SHA) if subsets else {}
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, now=NOW, **extra,
                upstream_specs_sha256=SPECS, node_reference_sha256=NODE_REFERENCE_SHA,
                package_file=FILE, node_index=dict(registry_url=REGISTRY, body=index),
                synthetic_github_pages=True, cases=inputs, observed=report,
                live_registry=False, project_code=False, tool_execution=False, stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--reference-root", required=True, type=Path)
    cli.add_argument("--node", required=True, type=Path)
    cli.add_argument("--subsets", action="store_true", help="Check the six one- and two-tool selections")
    mode = cli.add_mutually_exclusive_group(required=True)
    mode.add_argument("--output", type=Path)
    mode.add_argument("--verify", type=Path)
    args = cli.parse_args()
    result = capture(args.reference_root.resolve(), args.node.resolve(), subsets=args.subsets)
    raw = (json.dumps(result, sort_keys=True, indent=2) + "\n").encode()
    if args.verify:
        require(args.verify.read_bytes() == raw)
    else:
        with args.output.open("xb") as output:
            output.write(raw)
    print(json.dumps(dict(sha256=sha(raw), manifests=len(result["observed"]["rows"]),
                          in_memory_pages=result["observed"]["pages"])))


if __name__ == "__main__":
    main()
