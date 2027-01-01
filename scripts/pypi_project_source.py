"""Offline pinned PyPI project JSON, lookup, local literal edit and replan.

The actual manager and datasource run against the archived project responses.
Only the final two profiles additionally mark one file of 0.1.7 as yanked.
No Simple API, package manager, lock worker or registry access.
"""
import argparse
from copy import deepcopy
from datetime import datetime
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from github_release_literal_source import NODE_SHA, sha
from groups_oracle import verify

# The source normalizes registry bases before deriving the project path.
REGISTRY = "https://pypi.org/pypi"
AZURE = "azure-cli-monitor"
YANKED = "azure-latest-mixed"
MODULES = "lib/modules/"
DATASOURCE = MODULES + "datasource/pypi/"
FIXTURES = {
    "numpy": "ff33dc4fa9a95766d1e3af8ebd411dc008e6904d35eada0adf64eb11e02bc252",
    AZURE: "262ae6d4d887911b7468842ed48f3e360ec4d3889e0a602678aeb4bce67fdf00",
}
SPECS = {
    "lib/data/source-urls.json":
        "2be67f1e64f0674ea232dc19ca3f26ef87dd62094ee701bfffcc73a48fafab60",
    MODULES + "datasource/index.ts":
        "46d3257001a6197b097832ac08e94b9583991301cfbff4c643fad9000f909ed8",
    "lib/workers/repository/process/lookup/filter.ts":
        "d35fdcfa04dc04d671925dd6af25c5f8147b133a2b31ff91f140510c86909c36",
    DATASOURCE + "index.ts":
        "1b1ed38e1316fb22ac45c1e3ff9b3bcfc872e17632580cc5838d9dca8afe93dd",
    DATASOURCE + "schema.ts":
        "00bba741f946dc93446dc2914842135edec4855cff4a68b7e32e72a50e27f62e",
    MODULES + "manager/pip_requirements/extract.spec.ts":
        "13c0b42b872d07eb78e521294e34b99ed11738a1c42ad99295df880f88c51b54",
    MODULES + "manager/pep621/extract.spec.ts":
        "62c4b4cf48a714189d0a4d6247788c46909fc7183b79cd28834e0c8676aabb92",
    MODULES + "manager/pipenv/extract.spec.ts":
        "41eb6d8a2b09d3e6c5289890b073a089acc93b39d66868c6cc095b414814861a",
}
FILES = {
    "pip_requirements": ("requirements.txt", "{name}=={version}\n"),
    "pep621": ("pyproject.toml", "[project]\nname = 'demo'\ndependencies = ['{name}=={version}']\n"),
    "pipenv": ("Pipfile", '[packages]\n{name} = "=={version}"\n'),
}
PROFILES = (
    ("earliest", "numpy", "1.5.0", "10 days"),
    ("ordinary", AZURE, "0.1.5", None),
    ("age", AZURE, "0.1.4", "3 days"),
    ("latest-mixed", YANKED, "0.1.5", None),
    ("current-mixed", YANKED, "0.1.6", None),
)


def cases():
    for profile, project, current, age in PROFILES:
        package = AZURE if project == YANKED else project
        day = "2014-08-02" if package == "numpy" else "2018-05-23"
        now = int(datetime.fromisoformat(day + "T00:00:00+00:00").timestamp())
        config = {} if age is None else dict(minimumReleaseAge=age)
        for manager, (file, template) in FILES.items():
            yield dict(label=f"{profile}:{manager}", project=project, now=now, config=config,
                       manager=manager, packageFile=file, packageName=package, current=current,
                       manifest=template.format(name=package, version=current))


def projects(root):
    originals = {}
    for name, digest in FIXTURES.items():
        body = (root / DATASOURCE / "__fixtures__" / (name + ".json")).read_bytes()
        require(sha(body) == digest)
        data = load(body)
        require(data["info"]["name"] == name)
        originals[name] = data
    files = originals[AZURE]["releases"]
    require([bool(f.get("yanked")) for f in files["0.1.6"]] == [False, True])
    require([bool(f.get("yanked")) for f in files["0.1.7"]] == [False, False])
    originals[YANKED] = deepcopy(originals[AZURE])
    originals[YANKED]["releases"]["0.1.7"][0]["yanked"] = True
    return originals


def project(data):
    # Keep only fields consumed by the source schema. The worker checks
    # equality after decoding both the full and the compact project.
    def keep(obj, fields):
        return {key: obj[key] for key in fields if key in obj}

    info = keep(data["info"], ("name", "home_page", "project_urls"))
    fields = ("upload_time", "requires_python", "yanked")
    releases = {v: [keep(f, fields) for f in fs] for v, fs in data["releases"].items()}
    return dict(info=info, releases=releases)


PROBE = r"""
import {readFileSync,writeFileSync} from 'node:fs';
import {json} from 'node:stream/consumers';
import {mock} from 'node:test';
import {isDeepStrictEqual} from 'node:util';
import {Settings} from 'luxon';
import {init} from './lib/logger/index.ts';
import {getConfig} from './lib/config/defaults.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getManagerConfig,applyDatasourceDefaultConfig} from './lib/config/index.ts';
import {getDatasourceFor} from './lib/modules/datasource/common.ts';
import {PypiResponse} from './lib/modules/datasource/pypi/schema.ts';
import {extractPackageFile as pip_requirements} from './lib/modules/manager/pip_requirements/extract.ts';
import {extractPackageFile as pep621} from './lib/modules/manager/pep621/extract.ts';
import {extractPackageFile as pipenv} from './lib/modules/manager/pipenv/extract.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';

const {registry,originals,projects,cases}=await json(process.stdin);
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();
await init();
const managers={pip_requirements,pep621,pipenv};
const pypi=getDatasourceFor('pypi'), getReleases=pypi.getReleases.bind(pypi);
const rows=[],catalogs={};
let requests=0;
pypi.http.get=async()=>{throw Error('unexpected Simple API fallback')};
for (const key of Object.keys(projects)) {
  if(!isDeepStrictEqual(PypiResponse.parse(originals[key]),PypiResponse.parse(projects[key])))
    throw Error('project fields changed '+key);
}

async function lookup(c,text,body) {
  reset();
  const {manager,packageFile,packageName}=c;
  const extracted=await managers[manager](text,packageFile,{});
  if (extracted?.deps?.length!==1||extracted.lockFiles?.length||extracted.registryUrls?.length)
    throw Error('unexpected extraction '+c.label);
  const [dep]=extracted.deps;
  normalizeDepNames(dep);
  if (dep.skipReason||dep.datasource!=='pypi'||dep.packageName!==packageName||
      dep.depName!==packageName||dep.registryUrls?.length||dep.currentValue!=='=='+dep.currentVersion)
    throw Error('unexpected identity '+c.label);
  let query,raw;
  pypi.http.getJson=async(url,opts,schema)=>{
    if (String(url)!==registry+'/'+packageName+'/json'||query||schema!==PypiResponse||
        Object.keys(opts.headers).length)
      throw Error('unexpected project request '+c.label);
    query={packageName,url:String(url)};
    requests++;
    return {body:schema.parse(body)};
  };
  pypi.getReleases=async cfg=>{
    if (cfg.packageName!==packageName||cfg.registryUrl!==registry||raw)
      throw Error('unexpected project identity '+c.label);
    const result=await getReleases(cfg);
    raw=structuredClone(result);
    return result;
  };
  const cfg=applyDatasourceDefaultConfig({...getManagerConfig(getConfig(),manager),
    ...dep,...c.config,manager,packageFile,pinDigests:false});
  const {val,err}=(await lookupUpdates(cfg)).unwrap();
  if(err||!val||val.skipReason||val.warnings.length||!query||!raw?.releases?.length)
    throw Error('incomplete project lookup '+c.label);
  const receipt={query,raw};
  if(catalogs[c.project]&&!isDeepStrictEqual(catalogs[c.project],receipt))
    throw Error('source receipt changed '+c.label);
  catalogs[c.project]=receipt;
  const observed={
    datasource:dep.datasource,depName:dep.depName,packageName:dep.packageName,
    currentValue:dep.currentValue,currentVersion:val.currentVersion,
    currentTimestamp:val.currentVersionTimestamp,versioning:val.versioning,sourceUrl:val.sourceUrl,
    ignoreDeprecated:cfg.ignoreDeprecated,minimumReleaseAgeBuffer:cfg.minimumReleaseAgeBuffer,
    updates:val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType,
      published:u.releaseTimestamp,pending:u.pendingChecks??false,waiting:u.pendingVersions??[]})),
  };
  return {cfg,observed,ready:val.updates.filter(u=>!u.pendingChecks)};
}
for (const [index,c] of cases.entries()) {
  mock.timers.setTime(c.now*1000);
  const localDir=process.env.HOME+'/'+index;
  GlobalConfig.set({localDir});
  const path=localDir+'/'+c.packageFile;
  writeFileSync(path,c.manifest);
  const first=await lookup(c,c.manifest,originals[c.project]);
  let after=c.manifest;
  if(first.ready.length>1) throw Error('ambiguous pin '+c.label);
  if(first.ready.length===1) {
    after=await doAutoReplace({...first.cfg,...first.ready[0],depIndex:0},c.manifest,false);
    if(typeof after!=='string'||after===c.manifest) throw Error('missing edit '+c.label);
  }
  if(readFileSync(path,'utf8')!==after) throw Error('buffer mismatch '+c.label);
  const fresh=await lookup(c,after,projects[c.project]);
  if(fresh.ready.length) throw Error('fresh ready pin '+c.label);
  rows.push({label:c.label,first:first.observed,after,replan:fresh.observed});
}
console.log(JSON.stringify({requests,catalogs,rows}));
"""


def release_rows(body):
    result = []
    for version, files in body["releases"].items():
        require(files and all(not f.get("requires_python") for f in files))
        # These two fixtures have UTC timestamps with whole seconds only.
        dates = [datetime.fromisoformat(f["upload_time"]) for f in files]
        require(all(d.tzinfo is None and d.microsecond == 0 for d in dates))
        timestamp = min(dates).isoformat(timespec="milliseconds") + "Z"
        release = dict(version=version, releaseTimestamp=timestamp, constraints=dict(python=[]))
        if any(f.get("yanked") for f in files):
            release["isDeprecated"] = True
        result.append(release)
    return result


def check(inputs, compact, report):
    require(report["requests"] == 30 and len(report["rows"]) == len(inputs) == 15)
    require(set(report["catalogs"]) == set(compact))
    for key, body in compact.items():
        receipt = report["catalogs"][key]
        name = body["info"]["name"]
        require(receipt["query"] == dict(packageName=name, url=REGISTRY + "/" + name + "/json"))
        raw = receipt["raw"]
        require(raw["releases"] == release_rows(body))
        info = body["info"]
        expected_source = info.get("home_page") or info["project_urls"]["source"]
        require(raw["sourceUrl"] == expected_source)
    for case, row in zip(inputs, report["rows"], strict=True):
        require(row["label"] == case["label"])
        raw = report["catalogs"][case["project"]]["raw"]
        dates = {r["version"]: r["releaseTimestamp"] for r in raw["releases"]}
        current = case["current"]
        edited = case["manifest"]
        for phase in ("first", "replan"):
            obs = row[phase]
            require(obs["datasource"] == "pypi" and obs["versioning"] == "pep440")
            require(obs["packageName"] == obs["depName"] == case["packageName"])
            require(obs["currentVersion"] == current and obs["currentValue"] == "==" + current)
            require(obs["ignoreDeprecated"] is True and obs["minimumReleaseAgeBuffer"] == "30 minutes")
            require(obs["sourceUrl"] == raw["sourceUrl"])
            ready = [update for update in obs["updates"] if not update["pending"]]
            require(len(ready) <= (1 if phase == "first" else 0))
            if ready:
                next_version = ready[0]["version"]
                require(ready[0]["published"] == dates[next_version])
                require(ready[0]["value"] == "==" + next_version)
                edited = edited.replace("==" + current, "==" + next_version)
                current = next_version
        require(row["after"] == edited)


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    for path, digest in SPECS.items():
        require(sha((root / path).read_bytes()) == digest)
    originals = projects(root)
    compact = {key: project(data) for key, data in originals.items()}
    inputs = list(cases())
    payload = dict(registry=REGISTRY, originals=originals, projects=compact, cases=inputs)
    with TemporaryDirectory(prefix="renovo-pypi-project-") as home:
        for index in range(len(inputs)):
            (Path(home) / str(index)).mkdir()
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
        check(inputs, compact, report)
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(report)) from exc
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, registry=REGISTRY,
                upstream_specs_sha256=SPECS, upstream_projects_sha256=FIXTURES,
                synthetic=dict(project=YANKED, base=AZURE, version="0.1.7", file_index=0, yanked=True),
                cases=inputs, projects=compact, observed=report, live_registry=False,
                project_code=False, tool_execution=False, stage=False)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--reference-root", required=True, type=Path)
    cli.add_argument("--node", required=True, type=Path)
    mode = cli.add_mutually_exclusive_group(required=True)
    mode.add_argument("--output", type=Path)
    mode.add_argument("--verify", type=Path)
    args = cli.parse_args()
    result = capture(args.reference_root.resolve(), args.node.resolve())
    raw = (json.dumps(result, sort_keys=True, indent=2) + "\n").encode()
    if args.verify:
        require(args.verify.read_bytes() == raw)
    else:
        with args.output.open("xb") as output:
            output.write(raw)
    report = result["observed"]
    print(json.dumps(dict(sha256=sha(raw), manifests=len(report["rows"]),
                          edited=sum(c["manifest"] != r["after"] for c, r in
                                     zip(result["cases"], report["rows"], strict=True)),
                          in_memory_requests=report["requests"])))


if __name__ == "__main__":
    main()
