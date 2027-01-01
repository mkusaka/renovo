"""Observe an unlocked v2 Chart.yaml with Renovate's helmv3 manager.

The in-memory HTTP text is the complete historical index; its URLs remain
inert. Only one temporary Chart.yaml can be overwritten by the literal
worker. No chart downloads, artifact worker, Helm CLI, lock or real registry.
"""
import argparse
from datetime import datetime
import json
import os
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from github_release_literal_source import NODE_SHA, sha
from groups_oracle import verify
from helm_oracle import INDEXES

MANIFEST = "Chart.yaml"
REGISTRY = "https://charts.helm.sh/stable"
FIXTURE = "lib/modules/datasource/helm/__fixtures__/index.yaml"
INDEX_SHA, CHARTS = INDEXES["index.yaml"]
COUNTS = {name: n for name, n in CHARTS.items() if name != "ambassador"}
ROOT_VERSION = "0.8.0"
NOW = 1559553996  # 2019-06-03T09:26:36Z


def body(root):
    path = root / FIXTURE
    require(path.is_file() and not path.is_symlink() and path.stat().st_size == 60381)
    raw = path.read_bytes()
    require(sha(raw) == INDEX_SHA)
    return raw.decode()


def records(text):
    """Read only this archive's top-level release fields, independently of the probe."""
    require(sha(text.encode()) == INDEX_SHA)
    parts = re.split(r"^  ([a-z0-9-]+):\n", text, flags=re.M)
    require(parts[0] == "apiVersion: v1\nentries:\n")
    require(parts[1::2] == [*COUNTS, "ambassador"])
    out = {}
    for chart, block in zip(parts[1::2], parts[2::2], strict=True):
        entries = []
        # The first key can be appVersion. Nested lists start four spaces in.
        for item in re.split("^  - ", block, flags=re.M)[1:]:
            pairs = re.findall(r"^    (name|version|created|digest|deprecated): (.+)$",
                               "    " + item, flags=re.M)
            fields = dict(pairs)
            require(len(fields) == len(pairs) and fields.pop("name") == chart)
            require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", fields["version"]))
            require(re.fullmatch("[0-9a-f]{64}", fields["digest"]))
            entries.append(fields)
        require(len({r["version"] for r in entries}) == len(entries) == CHARTS[chart])
        out[chart] = entries
    require([(k, v["version"]) for k, rows in out.items() for v in rows if "created" not in v]
            == [("ambassador", "1.0.0")])
    require([(k, v["version"], v["deprecated"]) for k, rows in out.items()
             for v in rows if "deprecated" in v] == [("acs-engine-autoscaler", "2.2.2", "true")])
    return out


def cases():
    def case(label, name, current, *, now=NOW, **config):
        manifest = (f"apiVersion: v2\nname: demo\nversion: {ROOT_VERSION}\ndependencies:\n"
                    f'  - name: {name}\n    version: "{current}"\n    repository: {REGISTRY}\n')
        return dict(label=label, name=name, current=current, now=now, manifest=manifest,
                    config=dict(separateMajorMinor=False, **config))

    acs = "acs-engine-autoscaler"
    yield case("acs-current", acs, "2.2.2")
    yield case("acs-raw-deprecated", acs, "2.2.1")
    yield case("acs-major", acs, "1.0.0")
    yield case("acs-bound", acs, "2.2.0",
               packageRules=[dict(matchPackageNames=[acs], allowedVersions="<2.2.2")])
    yield case("aerospike-current", "aerospike", "0.2.8")
    yield case("aerospike-patch", "aerospike", "0.2.7")
    yield case("aerospike-minor", "aerospike", "0.1.7")
    yield case("aerospike-age", "aerospike", "0.2.6", minimumReleaseAge="2 days")
    yield case("airflow-before", "airflow", "2.8.5", minimumReleaseAge="1 day")
    yield case("airflow-after", "airflow", "2.8.5", now=NOW + 1, minimumReleaseAge="1 day")
    yield case("airflow-no-buffer", "airflow", "2.8.5",
               minimumReleaseAge="1 day", minimumReleaseAgeBuffer="0 seconds")
    yield case("airflow-older", "airflow", "2.8.4", minimumReleaseAge="1 day")


PROBE = r"""
import {readFileSync,writeFileSync} from 'node:fs';
import {json} from 'node:stream/consumers';
import {mock} from 'node:test';
import {isDeepStrictEqual} from 'node:util';
import {Settings} from 'luxon';
import {init} from './lib/logger/index.ts';
import {getConfig} from './lib/config/defaults.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {getManagerConfig,applyDatasourceDefaultConfig,mergeChildConfig} from './lib/config/index.ts';
import {getDatasourceFor,getDefaultVersioning} from './lib/modules/datasource/common.ts';
import {calculateMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {extractPackageFile} from './lib/modules/manager/helmv3/extract.ts';
import {api as versioning} from './lib/modules/versioning/helm/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';

const {registry,packageFile,rootVersion,index,cases}=await json(process.stdin);
const manager='helmv3',file=process.env.HOME+'/'+packageFile;
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();
const helm=getDatasourceFor('helm'), getReleases=helm.getReleases.bind(helm);
const catalogs={},rows=[];
let requests=0, lookups=0;
helm.http.getText=async (url,options)=>{
  if(url!=='index.yaml'||options?.baseUrl!==registry+'/'||options.method!=='get')
    throw Error('unexpected Helm index request');
  requests++;
  return {body:index};
};

async function lookup(c,content){
  reset();
  const managerConfig=getManagerConfig(getConfig(),manager);
  const extracted=await extractPackageFile(content,packageFile,managerConfig);
  if(extracted?.deps?.length!==1||extracted.lockFiles?.length||
     extracted.packageFileVersion!==rootVersion||extracted.datasource!=='helm')
    throw Error('not one unlocked v2 chart '+c.label);
  const [dep]=extracted.deps;
  normalizeDepNames(dep);
  const {depName,packageName,registryUrls,currentValue}=dep;
  if(depName!==c.name||packageName!==c.name||dep.skipReason||dep.lockedVersion||
      dep.currentDigest||!isDeepStrictEqual(registryUrls,[registry]))
    throw Error('unexpected Helm declaration '+c.label);
  let observed;
  helm.getReleases=async cfg=>{
    if(observed||cfg.registryUrl!==registry||cfg.packageName!==packageName)
      throw Error('wrong Helm index lookup '+c.label+' '+cfg.registryUrl);
    const source=await getReleases(cfg);
    if(!source?.releases?.length) throw Error('empty Helm response '+c.label);
    observed=structuredClone(source);
    lookups++;
    return source;
  };
  const {deps,...fileConfig}=extracted;
  const base=applyDatasourceDefaultConfig(mergeChildConfig(managerConfig,
    {...fileConfig,...dep,...c.config,manager,packageFile}));
  base.versioning??=getDefaultVersioning(base.datasource);
  const policy=await applyPackageRules(base,'pre-lookup');
  const {val,err}=(await lookupUpdates(policy)).unwrap();
  if(err||!val||val.skipReason||val.warnings.length||!observed)
    throw Error('incomplete Helm lookup '+JSON.stringify({label:c.label,requests,lookups,
      skip:val?.skipReason,warnings:val?.warnings}));
  if(catalogs[packageName]&&!isDeepStrictEqual(catalogs[packageName],observed))
    throw Error('catalog changed '+c.label);
  catalogs[packageName]=observed;
  const current=val.currentVersion;
  const row={manager,depName,packageName,registryUrls,currentValue,current,
    datasource:policy.datasource,rootVersion:fileConfig.packageFileVersion,
    currentSatisfies:!!current&&versioning.matches(current,currentValue),
    currentTimestamp:val.currentVersionTimestamp??null,versioning:val.versioning,
    configuredStrategy:policy.rangeStrategy,effectiveStrategy:resolveRangeStrategy(policy),
    ignoreDeprecated:policy.ignoreDeprecated,ignoreUnstable:policy.ignoreUnstable,
    separateMajorMinor:policy.separateMajorMinor,allowedVersions:policy.allowedVersions??null,
    minimumReleaseAge:policy.minimumReleaseAge??null,
    minimumReleaseAgeBuffer:policy.minimumReleaseAgeBuffer,
    effectiveAgeMs:calculateMinimumReleaseAgeMs(policy),
    updates:val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType,
      published:u.releaseTimestamp??null,pending:u.pendingChecks??false,
      waiting:u.pendingVersions??[],lockOnly:u.isLockfileUpdate??false,
      digest:u.newDigest??null}))};
  const ready=val.updates.filter(u=>!u.pendingChecks&&!u.isLockfileUpdate&&u.newValue!==currentValue);
  return {policy,row,ready};
}

for(const c of cases){
  mock.timers.setTime(c.now*1000);
  writeFileSync(file,c.manifest);
  const first=await lookup(c,c.manifest);
  if(first.ready.length>1) throw Error('multiple ready changes '+c.label);
  let after=c.manifest;
  if(first.ready.length){
    const [upgrade]=first.ready;
    if(!upgrade.newVersion||!upgrade.newValue) throw Error('no manifest requirement '+c.label);
    after=await doAutoReplace({...first.policy,...upgrade,depIndex:0},c.manifest,false);
    if(typeof after!=='string'||after===c.manifest) throw Error('no source edit '+c.label);
  }
  if(readFileSync(file,'utf8')!==after) throw Error('literal differs from local file '+c.label);
  const fresh=await lookup(c,after);
  if(fresh.ready.length) throw Error('another ready change '+c.label);
  rows.push({label:c.label,first:first.row,after,replan:fresh.row});
}
console.log(JSON.stringify({requests,lookups,catalogs,rows}));
"""


def ready(row):
    return [u for u in row["updates"]
            if not u["pending"] and not u["lockOnly"] and u["value"] != row["currentValue"]]


def expected(records):
    # The archived 'created' fields have 7–9 fractional digits, and the
    # original manager consumes millisecond precision. A raw deprecated
    # field is not emitted by this index schema. Check the entire row.
    return [dict(version=r["version"], newDigest=r["digest"],
                 releaseTimestamp=datetime.fromisoformat(
                     r["created"]).isoformat(timespec="milliseconds").replace("+00:00", "Z"))
            for r in records]


def check_observation(case, row, current, releases):
    config = case["config"]
    require(row["depName"] == row["packageName"] == case["name"])
    require(row["manager"] == "helmv3" and row["datasource"] == row["versioning"] == "helm")
    require(row["registryUrls"] == [REGISTRY] and row["rootVersion"] == ROOT_VERSION)
    require(row["configuredStrategy"] == "auto" and row["effectiveStrategy"] == "replace")
    require(row["ignoreDeprecated"] and row["ignoreUnstable"] and not row["separateMajorMinor"])
    require(row["allowedVersions"] == ("<2.2.2" if "packageRules" in config else None))
    require(row["minimumReleaseAge"] == config.get("minimumReleaseAge"))
    require(row["minimumReleaseAgeBuffer"] == config.get("minimumReleaseAgeBuffer", "30 minutes"))
    days = {None: 0, "1 day": 1, "2 days": 2}[row["minimumReleaseAge"]]
    buffer = 1800 if days and row["minimumReleaseAgeBuffer"] == "30 minutes" else 0
    require(row["effectiveAgeMs"] == (days * 86400 + buffer) * 1000)
    require(row["currentSatisfies"] and row["currentValue"] == row["current"] == current)
    require(row["currentTimestamp"] == releases[current]["releaseTimestamp"])
    for change in row["updates"]:
        require(not change["lockOnly"] and change["digest"] == releases[change["version"]]["newDigest"])
        require(change["value"] == change["version"])
        require(change["published"] == releases[change["version"]]["releaseTimestamp"])
        require(all(version in releases for version in change["waiting"]))


def check(inputs, text, report):
    archive = records(text)
    require(inputs == list(cases()) and len(inputs) == 12)
    require(report["lookups"] == len(inputs) * 2)
    require(1 <= report["requests"] <= report["lookups"])
    require(set(report["catalogs"]) == set(COUNTS))
    for chart, catalog in report["catalogs"].items():
        require(catalog["releases"] == expected(archive[chart]))
    for case, row in zip(inputs, report["rows"], strict=True):
        releases = report["catalogs"][case["name"]]["releases"]
        by_version = {r["version"]: r for r in releases}
        require(row["label"] == case["label"] and len(ready(row["first"])) <= 1)
        current = case["current"]
        check_observation(case, row["first"], current, by_version)
        after = case["manifest"]
        if edits := ready(row["first"]):
            before = f'    version: "{current}"'
            current = edits[0]["value"]
            require(after.count(before) == 1)
            after = after.replace(before, f'    version: "{current}"')
        require(row["after"] == after and not ready(row["replan"]))
        check_observation(case, row["replan"], current, by_version)


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    index = body(root)
    inputs = list(cases())
    payload = dict(registry=REGISTRY, packageFile=MANIFEST, rootVersion=ROOT_VERSION,
                   index=index, cases=inputs)
    with TemporaryDirectory(prefix="renovo-helm-index-") as home:
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             f"--allow-fs-write={Path(home) / MANIFEST}", "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                           "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(payload).encode(), capture_output=True, timeout=120)
    if run.returncode:
        raise ValueError(run.stderr.decode(errors="replace")[-1800:])
    observed = load(run.stdout)
    try:
        check(inputs, index, observed)
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(observed)) from exc
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA,
                upstream_index_sha256=INDEX_SHA, package_file=MANIFEST, registry=REGISTRY,
                cases=inputs, observed=observed,
                live_registry=False, project_code=False, tool_execution=False,
                downloaded_charts=False, lock_worker=False, stage=False)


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
    print(json.dumps(dict(sha256=sha(raw), cases=len(report["rows"]),
                          edits=sum(len(ready(r["first"])) for r in report["rows"]),
                          lookups=report["lookups"], in_memory_requests=report["requests"])))


if __name__ == "__main__":
    main()
