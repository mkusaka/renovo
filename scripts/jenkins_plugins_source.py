"""Observe the pinned Jenkins text manager and update site entirely offline.

Use only the two synthetic foobar responses in the public datasource test.
Every case reads and edits a single disposable text file. Never fetch
plugins, follow source or download links, launch Jenkins or run project code.
"""
import argparse
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from github_release_literal_source import NODE_SHA, sha
from groups_oracle import verify

SPEC = Path("lib/modules/datasource/jenkins-plugins/index.spec.ts")
SPEC_SHA = "20024e2a260210d24592901f1d1be2b742020ee2a3e8df8516d236c49d20468a"
REGISTRY = "https://updates.jenkins.io"
INFO = REGISTRY + "/current/update-center.actual.json"
VERSIONS = REGISTRY + "/current/plugin-versions.json"
PACKAGE = "foobar"
FILE = "jenkins/plugins.txt"
BEFORE = 1589416899  # 3.0.0 releaseTimestamp + 1 day + 30 minutes - 1 second
BUILD_BEFORE = 1589416199  # 2.0.0 buildDate + 133 days + 30 minutes - 1 second


def upstream(root):
    # Read only the two exact data literals, never execute the test.
    raw = (root / SPEC).read_bytes()
    require(sha(raw) == SPEC_SHA)
    lines = raw.decode().splitlines()

    def page(start, end, response):
        require(lines[start] == f"const jenkinsPlugins{response}: JenkinsPlugins{response}Response = {{")
        require(lines[end] == "};")
        body = "{\n" + "\n".join(lines[start + 1:end]) + "\n}"
        # This committed example has unquoted field names, single-quoted
        # strings, trailing commas and one timestamp type assertion.
        body = re.sub(r"^(\s*)([a-zA-Z]+):", r'\1"\2":', body, flags=re.M)
        body = body.replace(" as Timestamp,", ",").replace("'", '"')
        return load(re.sub(r",(\s*})", r"\1", body))

    info = page(10, 17, "Info")
    versions = page(19, 39, "Versions")
    require("returns package releases for a hit for info and releases" in lines[68])
    require([line.strip() for line in lines[70:78] if line.strip() and "httpMock" not in line] == [
        f".scope('{REGISTRY}')", ".get('/current/update-center.actual.json')",
        ".reply(200, jenkinsPluginsInfo);",
        f".scope('{REGISTRY}')", ".get('/current/plugin-versions.json')",
        ".reply(200, jenkinsPluginsVersions);"])
    require(info["plugins"][PACKAGE]["name"] == PACKAGE)
    rows = versions["plugins"][PACKAGE]
    require(list(rows) == ["1.0.0", "2.0.0", "3.0.0"])
    require(all(k == v["version"] for k, v in rows.items()))
    require(rows["2.0.0"]["buildDate"] == "Jan 02, 2020")
    require(rows["3.0.0"]["requiredCore"] == "2.164.3")
    stamp = datetime.fromisoformat(rows["3.0.0"]["releaseTimestamp"])
    require(int(stamp.timestamp()) + 88200 == BEFORE + 1)
    require(int(datetime(2020, 1, 2, tzinfo=timezone.utc).timestamp()) + 133 * 86400 + 1800 == BUILD_BEFORE + 1)
    return {INFO: info, VERSIONS: versions}


def cases():
    def case(label, current, *, now=BEFORE, **policy):
        return dict(label=label, current=current, now=now, manifest=f"{PACKAGE}:{current}\n",
                    config=dict(separateMajorMinor=False, **policy))

    yield case("current", "3.0.0")
    yield case("latest", "1.0.0")
    yield case("before", "2.0.0", minimumReleaseAge="1 day")
    yield case("after", "2.0.0", minimumReleaseAge="1 day", now=BEFORE + 2)
    yield case("zero", "2.0.0", minimumReleaseAge="1 day", minimumReleaseAgeBuffer="0 seconds")
    yield case("earlier", "1.0.0", minimumReleaseAge="1 day")
    yield case("build-before", "1.0.0", minimumReleaseAge="133 days", now=BUILD_BEFORE)
    yield case("build-after", "1.0.0", minimumReleaseAge="133 days", now=BUILD_BEFORE + 2)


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
import {JenkinsPluginsInfoResponse,JenkinsPluginsVersionsResponse}
  from './lib/modules/datasource/jenkins-plugins/schema.ts';
import {extractPackageFile} from './lib/modules/manager/jenkins/extract.ts';
import {api as versioning} from './lib/modules/versioning/maven/index.ts';
import {calculateMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';

const {registry,name,packageFile,info,versions,responses,cases}=await json(process.stdin);
const manager='jenkins',datasource='jenkins-plugins';
const path=process.env.HOME+'/'+packageFile;
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();

const site=getDatasourceFor(datasource),getReleases=site.getReleases.bind(site);
const requests=[],rows=[];
let catalog,lookups=0;
const schemas=new Map([[info,JenkinsPluginsInfoResponse],[versions,JenkinsPluginsVersionsResponse]]);
site.http.getJson=async (requested,schema)=>{
  if(!schemas.has(requested)||schema!==schemas.get(requested))
    throw Error('unexpected update site read '+requested);
  requests.push(requested);
  return {body:schema.parse(responses[requested])};
};

async function lookup(c,content){
  reset();
  const managerConfig=getManagerConfig(getConfig(),manager);
  const file=extractPackageFile(content,packageFile);
  if(file?.deps?.length!==1||file.lockFiles?.length)
    throw Error('not one ordinary plugin declaration '+c.label);
  const [dep]=file.deps;
  normalizeDepNames(dep);
  const {depName,packageName,currentValue}=dep;
  const depType=dep.depType??null;
  if(depName!==name||packageName!==name||dep.datasource!==datasource||depType!==null||
      dep.skipReason||dep.registryUrls?.length||dep.lockedVersion||dep.currentDigest||
      dep.gitRef||file.registryUrls?.length)
    throw Error('unexpected ordinary dependency '+JSON.stringify({dep,file}));
  let observed;
  site.getReleases=async cfg=>{
    if(observed||cfg.registryUrl!==registry||cfg.packageName!==name)
      throw Error('unexpected query '+c.label+' '+cfg.registryUrl+' '+cfg.packageName);
    const result=await getReleases(cfg);
    if(!result?.releases?.length) throw Error('empty update site result '+c.label);
    observed=structuredClone(result);
    lookups++;
    return result;
  };
  const {deps,...fileConfig}=file;
  const config=applyDatasourceDefaultConfig(mergeChildConfig(managerConfig,
    {...fileConfig,...dep,...c.config,manager,packageFile}));
  config.versioning??=getDefaultVersioning(config.datasource);
  const policy=await applyPackageRules(config,'pre-lookup');
  if(policy.constraints?.jenkins!=null||policy.constraintsFiltering==='strict')
    throw Error('core filtering not in scope');
  const {val,err}=(await lookupUpdates(policy)).unwrap();
  if(err||!val||val.skipReason||val.warnings.length||!observed)
    throw Error('incomplete lookup '+JSON.stringify({manager,label:c.label,reads:requests.length,
      lookups,skip:val?.skipReason,warnings:val?.warnings}));
  if(catalog&&!isDeepStrictEqual(catalog,observed))
    throw Error('update site changed '+c.label);
  catalog=observed;
  const current=val.currentVersion;
  const row={manager,packageFile,depName,packageName,depType,currentValue,current,
    datasource:policy.datasource,currentSatisfies:!!current&&versioning.matches(current,currentValue),
    currentTimestamp:val.currentVersionTimestamp??null,versioning:val.versioning,
    core:policy.constraints?.jenkins??null,filter:policy.constraintsFiltering??null,
    configuredStrategy:policy.rangeStrategy,effectiveStrategy:resolveRangeStrategy(policy),
    ignoreDeprecated:policy.ignoreDeprecated,ignoreUnstable:policy.ignoreUnstable,
    separateMajorMinor:policy.separateMajorMinor,minimumReleaseAge:policy.minimumReleaseAge??null,
    minimumReleaseAgeBuffer:policy.minimumReleaseAgeBuffer,
    minimumReleaseAgeBehaviour:policy.minimumReleaseAgeBehaviour,
    effectiveAgeMs:calculateMinimumReleaseAgeMs(policy),
    updates:val.updates.map(u=>({value:u.newValue,version:u.newVersion,kind:u.updateType,
      digest:u.newDigest??null,published:u.releaseTimestamp??null,pending:u.pendingChecks??false,
      waiting:u.pendingVersions??[],lockOnly:u.isLockfileUpdate??false}))};
  const ready=val.updates.filter(u=>!u.pendingChecks&&!u.isLockfileUpdate&&u.newValue!==currentValue);
  return {policy,row,ready};
}

for(const c of cases){
  mock.timers.setTime(c.now*1000);
  writeFileSync(path,c.manifest);
  const first=await lookup(c,c.manifest);
  if(first.ready.length>1) throw Error('multiple ready changes '+c.label);
  let after=c.manifest;
  if(first.ready.length){
    const [upgrade]=first.ready;
    after=await doAutoReplace({...first.policy,...upgrade,depIndex:0},c.manifest,false);
    if(typeof after!=='string'||after===c.manifest) throw Error('no source edit '+c.label);
  }
  if(readFileSync(path,'utf8')!==after) throw Error('literal differs from file '+c.label);
  const fresh=await lookup(c,after);
  if(fresh.ready.length) throw Error('another ready change '+c.label);
  rows.push({label:c.label,first:first.row,after,replan:fresh.row});
}
console.log(JSON.stringify({requests,lookups,catalog,rows}));
"""


def ready(row):
    return [u for u in row["updates"]
            if not u["pending"] and not u["lockOnly"] and u["value"] != row["currentValue"]]


def check_observation(row, case, current, dates):
    config = case["config"]
    require(row["depName"] == row["packageName"] == PACKAGE)
    require(row["manager"] == "jenkins" and row["packageFile"] == FILE and row["depType"] is None)
    require(row["datasource"] == "jenkins-plugins" and row["versioning"] == "maven")
    require(row["core"] is None and row["filter"] != "strict")
    require(row["configuredStrategy"] == "auto" and row["effectiveStrategy"] == "replace")
    require(row["ignoreUnstable"] and row["ignoreDeprecated"] and not row["separateMajorMinor"])
    require(row["minimumReleaseAgeBehaviour"] == "timestamp-required")
    require(row["minimumReleaseAge"] == config.get("minimumReleaseAge"))
    require(row["minimumReleaseAgeBuffer"] == config.get("minimumReleaseAgeBuffer", "30 minutes"))
    delay = {None: 0, "1 day": 86400, "133 days": 133 * 86400}[row["minimumReleaseAge"]]
    buffer = 1800 if delay and row["minimumReleaseAgeBuffer"] == "30 minutes" else 0
    require(row["effectiveAgeMs"] == (delay + buffer) * 1000)
    require(row["currentSatisfies"] and row["current"] == row["currentValue"] == current)
    require(row["currentTimestamp"] == dates[current])
    for change in row["updates"]:
        require(not change["lockOnly"] and change["digest"] is None)
        require(change["value"] == change["version"])
        require(change["published"] == dates[change["version"]])
        require(all(wait in dates for wait in change["waiting"]))


def check(responses, inputs, observed):
    require(inputs == list(cases()) and len(inputs) == 8)
    info = responses[INFO]["plugins"][PACKAGE]
    rows = responses[VERSIONS]["plugins"][PACKAGE]
    dates = {"1.0.0": None, "2.0.0": "2020-01-02T00:00:00.000Z", "3.0.0": "2020-05-13T00:11:40.000Z"}
    catalog = observed["catalog"]
    require(catalog["sourceUrl"] == info["scm"])
    releases = catalog["releases"]
    require(len(releases) == len(rows))
    for release, (version, record) in zip(releases, rows.items(), strict=True):
        require(release["version"] == version and release["downloadUrl"] == record["url"])
        require(release.get("releaseTimestamp") == dates[version])
        constraints = {"jenkins": [">=" + record["requiredCore"]]} if record.get("requiredCore") else None
        require(release.get("constraints") == constraints)
    require(observed["lookups"] == len(inputs) * 2)
    require(observed["requests"] == [INFO, VERSIONS] * observed["lookups"])
    for case, row in zip(inputs, observed["rows"], strict=True):
        require(row["label"] == case["label"] and len(ready(row["first"])) <= 1)
        current = case["current"]
        check_observation(row["first"], case, current, dates)
        after = case["manifest"]
        if edits := ready(row["first"]):
            require(after.count(current) == 1)
            after = after.replace(current, edits[0]["value"])
            current = edits[0]["version"]
        require(row["after"] == after and not ready(row["replan"]))
        check_observation(row["replan"], case, current, dates)


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    responses = upstream(root)
    inputs = list(cases())
    payload = dict(registry=REGISTRY, name=PACKAGE, packageFile=FILE, info=INFO,
                   versions=VERSIONS, responses=responses, cases=inputs)
    with TemporaryDirectory(prefix="renovo-jenkins-versions-") as home:
        plugin_list = Path(home) / FILE
        plugin_list.parent.mkdir()
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             f"--allow-fs-write={plugin_list}", "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                           "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(payload).encode(), capture_output=True, timeout=120)
        if run.returncode:
            raise ValueError(run.stderr.decode(errors="replace")[-1800:])
        require(list(Path(home).iterdir()) == [plugin_list.parent])
        require(list(plugin_list.parent.iterdir()) == [plugin_list])
    observed = load(run.stdout)
    try:
        check(responses, inputs, observed)
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(observed)) from exc
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, upstream_spec_sha256=SPEC_SHA,
                registry=REGISTRY, package_name=PACKAGE, responses=responses, file=FILE, cases=inputs,
                synthetic_upstream_example=True, core_filtering=False,
                observed=observed, synthetic_manifests=True, live_registry=False,
                project_code=False, artifact_download=False, tool_execution=False, lock_worker=False,
                stage=False)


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
    record = result["observed"]
    print(json.dumps(dict(sha256=sha(raw), cases=len(record["rows"]),
                          edits=sum(len(ready(r["first"])) for r in record["rows"]),
                          lookups=record["lookups"], in_memory_requests=len(record["requests"]))))


if __name__ == "__main__":
    main()
