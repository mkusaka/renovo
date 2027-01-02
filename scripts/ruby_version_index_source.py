"""Replay an archived Ruby release table through four pinned standalone managers.

Each source run sees just one synthetic, unlocked manifest. The Ruby
release table is supplied as inert text. No Ruby runtime, registry, changelog
page, project task, lockfile command, or package download is used.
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

FIXTURE = Path("lib/modules/datasource/ruby-version/__fixtures__/releases.html")
ARCHIVE_SHA = "d82c292633324ad9f0c793a8569368991c9ff31dc77caeb8d9c32e025a86f3ec"
REGISTRY = "https://www.ruby-lang.org/"
INDEX = REGISTRY + "en/downloads/releases/"
NAME = "ruby"
FILES = {
    ".ruby-version": ("ruby-version", "{}\n"),
    ".tool-versions": ("asdf", "ruby {}\n"),
    ".prototools": ("proto", 'ruby = "{}"\n'),
    "mise.toml": ("mise", '[tools]\nruby = "{}"\n'),
}
# 2018-12-25 (day only), normalized to UTC midnight by the pinned source.
AFTER = 1548289800  # 2.6.0 + 30 days + 30 minutes


def upstream(root):
    raw = (root / FIXTURE).read_bytes()
    require(sha(raw) == ARCHIVE_SHA)
    return {INDEX: raw.decode()}


def cases(file):
    def case(label, current, *, now=AFTER - 1, **policy):
        return dict(label=label, current=current, now=now,
                    manifest=FILES[file][1].format(current),
                    config=dict(separateMajorMinor=False, **policy))

    yield case("current", "2.6.0")
    yield case("latest", "1.8.7")
    yield case("before", "2.5.3", minimumReleaseAge="30 days")
    yield case("zero", "2.5.3", minimumReleaseAge="30 days", minimumReleaseAgeBuffer="0 seconds")
    yield case("earlier", "1.8.7", minimumReleaseAge="30 days")
    yield case("after", "2.5.3", now=AFTER, minimumReleaseAge="30 days")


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
import {extractPackageFile} from './lib/modules/manager/index.ts';
import {get as getVersioning} from './lib/modules/versioning/index.ts';
import {calculateMinimumReleaseAgeMs} from './lib/util/minimum-release-age.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';

const {registry,index,name,manager,packageFile,responses,cases}=await json(process.stdin);
const datasource='ruby-version',pkg=manager==='ruby-version'?name:datasource;
const path=process.env.HOME+'/'+packageFile;
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:cases[0].now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();

const site=getDatasourceFor(datasource),getReleases=site.getReleases.bind(site);
const requests=[],rows=[];
let catalog,lookups=0;
// Only this page is supplied. Release-note links stay strings.
site.http={
  hostType:datasource,
  getText:async url=>{
    if(url!==index||!Object.hasOwn(responses,url)) throw Error('unexpected Ruby index identifier');
    requests.push(url);
    return {body:responses[url]};
  }
};

async function lookup(c,content){
  reset();
  const defaults=mergeChildConfig(getConfig(),c.config);
  const managerConfig=getManagerConfig(defaults,manager);
  const file=await extractPackageFile(manager,content,packageFile,managerConfig);
  if(file?.deps?.length!==1||file.lockFiles?.length)
    throw Error('not one ordinary package '+c.label);
  const [dep]=file.deps;
  normalizeDepNames(dep);
  const {depName,packageName,currentValue}=dep;
  const depType=dep.depType??null;
  if(depName!==name||packageName!==pkg||dep.datasource!==datasource||depType!==(manager==='mise'?'tools':null)||
      dep.skipReason||dep.registryUrls?.length||
      dep.lockedVersion||dep.currentDigest||dep.gitRef||file.registryUrls?.length)
    throw Error('unexpected ordinary dependency '+JSON.stringify({dep,file}));
  let observed;
  site.getReleases=async cfg=>{
    if(observed||cfg.registryUrl!==registry||cfg.packageName!==pkg)
      throw Error('unexpected query '+c.label+' '+cfg.registryUrl+' '+cfg.packageName);
    const result=await getReleases(cfg);
    if(!result?.releases?.length) throw Error('empty Ruby result '+c.label);
    observed=structuredClone(result);
    lookups++;
    return result;
  };
  const fileConfig=mergeChildConfig(managerConfig,{...file,manager,packageFile});
  const config=applyDatasourceDefaultConfig(mergeChildConfig(fileConfig,dep));
  config.versioning??=getDefaultVersioning(config.datasource);
  const policy=await applyPackageRules(config,'pre-lookup');
  const versioning=getVersioning(policy.versioning);
  const {val,err}=(await lookupUpdates(policy)).unwrap();
  if(err||!val||val.skipReason||val.warnings.length||!observed)
    throw Error('incomplete lookup '+JSON.stringify({manager,label:c.label,reads:requests.length,
      lookups,skip:val?.skipReason,warnings:val?.warnings}));
  if(catalog&&!isDeepStrictEqual(catalog,observed))
    throw Error('Ruby catalog changed '+c.label);
  catalog=observed;
  const current=val.currentVersion;
  const row={manager,packageFile,depName,packageName,depType,currentValue,current,
    datasource:policy.datasource,currentSatisfies:!!current&&versioning.matches(current,currentValue),
    currentTimestamp:val.currentVersionTimestamp??null,versioning:val.versioning,
    single:versioning.isSingleVersion(currentValue),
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
const versioning=getVersioning(rows[0].first.versioning);
const stable=catalog.releases.filter(r=>versioning.isStable(r.version)).map(r=>r.version);
console.log(JSON.stringify({requests,lookups,catalog,stable,rows}));
"""


def ready(row):
    return [u for u in row["updates"]
            if not u["pending"] and not u["lockOnly"] and u["value"] != row["currentValue"]]


def release_rows(page):
    # This fixed source witness uses an unescaped three-cell table.
    table = page.split('<table class="release-list">', 1)[1].split("</table>", 1)[0]
    pattern = (r"<tr>\s*<td>Ruby ([^<]+)</td>\s*<td>([\d-]+)</td>\s*"
               r'<td><a href="(/en/news/[^"]+)">more\.\.\.</a></td>\s*</tr>')
    for version, day, path in re.findall(pattern, table):
        yield dict(version=version, releaseTimestamp=day + "T00:00:00.000Z",
                   changelogUrl=REGISTRY.rstrip("/") + path)


def check_observation(file, row, case, current, dates):
    config = case["config"]
    manager = FILES[file][0]
    direct = manager == "ruby-version"
    require(row["depName"] == NAME and row["packageName"] == (NAME if direct else "ruby-version"))
    require(row["depType"] == ("tools" if manager == "mise" else None))
    require(row["manager"] == manager and row["datasource"] == "ruby-version")
    require(row["packageFile"] == file and row["versioning"] == ("ruby" if direct else "semver"))
    require(row["single"] and row["configuredStrategy"] == "auto")
    require(row["effectiveStrategy"] == ("update-lockfile" if manager == "mise" else "replace"))
    require(row["ignoreUnstable"] and not row["separateMajorMinor"])
    require(row["minimumReleaseAgeBehaviour"] == "timestamp-required")
    require(row["minimumReleaseAge"] == config.get("minimumReleaseAge"))
    require(row["minimumReleaseAgeBuffer"] == config.get("minimumReleaseAgeBuffer", "30 minutes"))
    delay = {None: 0, "30 days": 30 * 86400}[row["minimumReleaseAge"]]
    buffer = 1800 if delay and row["minimumReleaseAgeBuffer"] == "30 minutes" else 0
    require(row["effectiveAgeMs"] == (delay + buffer) * 1000)
    require(row["currentSatisfies"] and row["current"] == row["currentValue"] == current)
    require(row["currentTimestamp"] == dates[current])
    for change in row["updates"]:
        require(not change["lockOnly"] and change["digest"] is None)
        require(change["value"] == change["version"] and change["version"] in dates)
        require(change["published"] == dates[change["version"]])
        require(all(version in dates for version in change["waiting"]))


def check(responses, file, inputs, observed):
    require(inputs == list(cases(file)) and len(inputs) == 6)
    require(observed["lookups"] == 2 * len(inputs) and observed["requests"] == [INDEX] * 12)
    rows = list(release_rows(responses[INDEX]))
    require(len(rows) == 8)
    catalog = observed["catalog"]
    require(catalog["sourceUrl"] == "https://github.com/ruby/ruby")
    require(catalog["homepage"] == REGISTRY.rstrip("/") and catalog["releases"] == rows)
    dates = {r["version"]: r["releaseTimestamp"] for r in rows}
    require(len(dates) == 8 and set(observed["stable"]) <= dates.keys())
    require({"2.6.0", "2.5.3", "1.8.7", "1.6.7"} <= set(observed["stable"]))
    require(int(datetime.fromisoformat(dates["2.6.0"]).timestamp()) + 30 * 86400 + 1800 == AFTER)
    for case, row in zip(inputs, observed["rows"], strict=True):
        require(row["label"] == case["label"] and len(ready(row["first"])) <= 1)
        current = case["current"]
        check_observation(file, row["first"], case, current, dates)
        after = case["manifest"]
        if edits := ready(row["first"]):
            require(after.count(current) == 1)
            after = after.replace(current, edits[0]["value"])
            current = edits[0]["version"]
        require(row["after"] == after and not ready(row["replan"]))
        check_observation(file, row["replan"], case, current, dates)


def observe(root, node, responses, file):
    inputs = list(cases(file))
    payload = dict(registry=REGISTRY, index=INDEX, name=NAME, manager=FILES[file][0],
                   packageFile=file, responses=responses, cases=inputs)
    with TemporaryDirectory(prefix="renovo-ruby-version-index-") as home:
        manifest = Path(home) / file
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             f"--allow-fs-write={manifest}", "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                           "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(payload).encode(), capture_output=True, timeout=120)
        if run.returncode:
            raise ValueError(run.stderr.decode(errors="replace")[-1800:])
        require(list(Path(home).iterdir()) == [manifest])
    return dict(cases=inputs, observed=load(run.stdout))


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    responses = upstream(root)
    records = {f: observe(root, node, responses, f) for f in FILES}
    try:
        for file, record in records.items():
            check(responses, file, record["cases"], record["observed"])
            require(record["observed"]["catalog"] == records[".ruby-version"]["observed"]["catalog"])
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(records)) from exc
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, archive_sha256=ARCHIVE_SHA,
                registry=REGISTRY, dep_name=NAME, responses=responses, records=records,
                synthetic_manifests=True, live_registry=False, project_code=False,
                sdk_execution=False, tool_execution=False, artifact_download=False,
                restore=False, lock_worker=False, stage=False)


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
    summary = {}
    for file, record in result["records"].items():
        observed = record["observed"]
        summary[file] = dict(cases=len(observed["rows"]), lookups=observed["lookups"],
                             edits=sum(len(ready(row["first"])) for row in observed["rows"]),
                             in_memory_reads=len(observed["requests"]), stable=observed["stable"])
    print(json.dumps(dict(sha256=sha(raw), files=summary)))


if __name__ == "__main__":
    main()
