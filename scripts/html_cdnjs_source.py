"""Observe the pinned HTML manager and cdnjs lookup on inert, local documents.

The metadata is a complete upstream fixture. The documents are controlled
examples; no browser, asset, SRI digest, registry or project is consulted.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from github_release_literal_source import NODE_SHA, sha
from groups_oracle import verify

LIBRARY = "d3-force"
ASSET = "d3-force.js"
PACKAGE = LIBRARY + "/" + ASSET
HOST = "https://cdnjs.cloudflare.com/ajax/libs/" + LIBRARY + "/"
REGISTRY = "https://api.cdnjs.com/"
URL = REGISTRY + "libraries/" + LIBRARY + "?fields=homepage,repository,versions"
FIXTURE = "lib/modules/datasource/cdnjs/__fixtures__/d3-force.json"
ARCHIVE_SHA = "168ad7d159bd15d7ae886f6326d06c6eb8ccc54bdc3f15c4bd14a87d8b067b3a"
SPECS = {
    "lib/modules/datasource/cdnjs/index.spec.ts":
        "e03f200aa02d57a3f66540af1202b6dca4fdf18e3ce77b81041362f343d5f536",
    "lib/modules/manager/html/extract.spec.ts":
        "11665a5fc5c369da1442de58512ea8de59486699b5e9153bb602de876002aec7",
}
FILES = ("index.html", "site/example.htm")
NOW = 1727740800


def body(root):
    raw = (root / FIXTURE).read_bytes()
    require(sha(raw) == ARCHIVE_SHA)
    return load(raw)


def cases():
    def case(label, path, value, template, *, bounded=False):
        url = HOST + value + "/" + ASSET
        rule = dict(matchPackageNames=[PACKAGE], allowedVersions="<3.0.0")
        config = {"packageRules": [rule]} if bounded else {}
        manifest = template.replace("{asset}", url)
        require(path in FILES and manifest.count(url) == 1)
        return dict(label=label, packageFile=path, current=value, config=config, manifest=manifest)

    script = '<script src="{asset}"></script>\n'
    module = '<script type="text/javascript"\n    src="{asset}"></script>'
    preload = '<link rel="preload" as="script" href="{asset}">\n'
    yield case("script-major", FILES[0], "2.1.1", script)
    yield case("script-minor", FILES[1], "2.0.1", script, bounded=True)
    yield case("script-patch", FILES[0], "2.1.0", module, bounded=True)
    yield case("script-document", FILES[1], "2.1.1",
               '<!doctype html>\r\n<html><head><title>2.1.1</title>\r\n'
               '  <script src="{asset}"></script>\r\n</head></html>\r\n')
    yield case("preload-major", FILES[0], "2.1.1", preload)
    yield case("preload-minor", FILES[1], "2.0.0",
               "<link rel='preload' as='script'\n href='{asset}' />", bounded=True)
    yield case("bounded-head", FILES[1], "2.1.1", preload, bounded=True)
    yield case("script-head", FILES[0], "3.0.0", script)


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
import {CdnjsAPIVersionResponse} from './lib/modules/datasource/cdnjs/schema.ts';
import {extractPackageFile} from './lib/modules/manager/html/index.ts';
import {reset} from './lib/util/cache/memory/index.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {lookupUpdates} from './lib/workers/repository/process/lookup/index.ts';
import {doAutoReplace} from './lib/workers/repository/update/branch/auto-replace.ts';

const {registry,library,packageName,url,body,cases,now}=await json(process.stdin);
const manager='html', rows=[];
Settings.defaultZone='utc';
mock.timers.enable({apis:['Date'],now:now*1000});
Settings.now=()=>Date.now();
GlobalConfig.set({localDir:process.env.HOME});
await init();
const cdn=getDatasourceFor('cdnjs');
const getReleases=cdn.getReleases.bind(cdn);
let requests=0, digestRequests=0, catalog;
cdn.getDigest=async ()=>{digestRequests++; throw Error('unexpected digest call')};

async function lookup(c,content){
  reset();
  const result=extractPackageFile(content);
  if(result?.deps.length!==1) throw Error('unexpected declaration count '+c.label);
  const [dep]=result.deps;
  normalizeDepNames(dep);
  const {depName,currentValue,datasource,replaceString}=dep;
  if(depName!==library||dep.packageName!==packageName||datasource!=='cdnjs'||
     dep.currentDigest||dep.skipReason||!replaceString||!content.includes(replaceString))
    throw Error('not an ordinary HTML declaration '+c.label);
  const calls=[];
  let observed;
  cdn.http.getJson=async (request,options,schema)=>{
    if(String(request)!==url||schema!==CdnjsAPIVersionResponse||calls.length)
      throw Error('unexpected cdnjs request '+c.label);
    calls.push(String(request));
    return {body:schema.parse(body)};
  };
  cdn.getReleases=async cfg=>{
    if(observed||cfg.packageName!==packageName||cfg.registryUrl!==registry)
      throw Error('unexpected cdnjs package or registry '+c.label);
    const source=await getReleases(cfg);
    if(!source?.releases?.length) throw Error('missing catalog '+c.label);
    observed={query:{packageName,registryUrl:cfg.registryUrl,url},source:structuredClone(source)};
    return source;
  };
  const base=applyDatasourceDefaultConfig(mergeChildConfig(getManagerConfig(getConfig(),manager),
    {...dep,...c.config,manager,packageFile:c.packageFile}));
  base.versioning??=getDefaultVersioning(datasource);
  const policy=await applyPackageRules(base,'pre-lookup');
  const {val,err}=(await lookupUpdates(policy)).unwrap();
  if(digestRequests||err||!val||val.skipReason||val.warnings.length||!observed||
     !isDeepStrictEqual(calls,[url])||val.updates.some(u=>u.newDigest||u.isPinDigest))
    throw Error('incomplete HTML lookup '+JSON.stringify({label:c.label,calls,
      skip:val?.skipReason,warnings:val?.warnings}));
  if(catalog&&!isDeepStrictEqual(catalog,observed)) throw Error('changed catalog '+c.label);
  catalog=observed;
  requests+=calls.length;
  const row={depName,packageName,datasource,currentValue,replaceString,
    current:val.currentVersion,versioning:val.versioning,sourceUrl:val.sourceUrl??null,
    allowedVersions:policy.allowedVersions??null,pinDigests:policy.pinDigests,
    ignoreUnstable:policy.ignoreUnstable,updates:val.updates.map(u=>({
      value:u.newValue,version:u.newVersion,kind:u.updateType,
      pending:u.pendingChecks??false,lockOnly:u.isLockfileUpdate??false
    }))};
  const ready=val.updates.filter(u=>!u.pendingChecks&&!u.isLockfileUpdate&&u.newValue!==currentValue);
  return {policy,row,ready};
}

for(const c of cases){
  const file=process.env.HOME+'/'+c.packageFile;
  writeFileSync(file,c.manifest);
  const first=await lookup(c,c.manifest);
  if(first.ready.length>1) throw Error('multiple literal changes '+c.label);
  let after=c.manifest;
  if(first.ready.length){
    const [upgrade]=first.ready;
    if(!upgrade.newVersion||!upgrade.newValue) throw Error('missing selected literal '+c.label);
    after=await doAutoReplace({...first.policy,...upgrade,depIndex:0},c.manifest,false);
    if(typeof after!=='string'||after===c.manifest) throw Error('no source edit '+c.label);
  }
  if(readFileSync(file,'utf8')!==after) throw Error('file differs from result '+c.label);
  const fresh=await lookup(c,after);
  if(fresh.ready.length) throw Error('another ready change '+c.label);
  rows.push({label:c.label,first:first.row,after,replan:fresh.row});
}
console.log(JSON.stringify({catalog,requests,digestRequests,rows}));
"""


def ready(observation):
    return [u for u in observation["updates"]
            if not u["pending"] and not u["lockOnly"] and u["value"] != observation["currentValue"]]


def verify_lookup(case, row, current, text, versions):
    require(row["depName"] == LIBRARY and row["packageName"] == PACKAGE)
    require(row["datasource"] == "cdnjs" and row["versioning"] == "semver")
    require(row["current"] == row["currentValue"] == current and current in versions)
    require(row["pinDigests"] is False and row["ignoreUnstable"] is True)
    rule = case["config"].get("packageRules", [{}])[0]
    require(row["allowedVersions"] == rule.get("allowedVersions"))
    target = HOST + current + "/" + ASSET
    require(target in row["replaceString"] and text.count(row["replaceString"]) == 1)
    require(row["replaceString"].startswith(("<script ", "<link ")) and row["replaceString"].endswith(">"))
    require(ready(row) == row["updates"] and len(row["updates"]) <= 1)
    for update in row["updates"]:
        require(update["value"] == update["version"] and update["value"] in versions)
        require(update["kind"] in ("major", "minor", "patch"))


def check(inputs, metadata, observed):
    require(inputs == list(cases()) and len(inputs) == 8)
    require(observed["requests"] == 2 * len(inputs) and observed["digestRequests"] == 0)
    versions = metadata["versions"]
    require(len(versions) == len(set(versions)) == 37)
    query = dict(packageName=PACKAGE, registryUrl=REGISTRY, url=URL)
    source = dict(homepage=metadata["homepage"], sourceUrl=metadata["repository"]["url"],
                  releases=[dict(version=v) for v in versions])
    require(observed["catalog"] == dict(query=query, source=source))
    for case, row in zip(inputs, observed["rows"], strict=True):
        require(row["label"] == case["label"])
        current, text = case["current"], case["manifest"]
        verify_lookup(case, row["first"], current, text, versions)
        if edits := ready(row["first"]):
            before = HOST + current + "/" + ASSET
            current = edits[0]["value"]
            require(text.count(before) == 1)
            text = text.replace(before, HOST + current + "/" + ASSET)
        require(row["after"] == text and not ready(row["replan"]))
        verify_lookup(case, row["replan"], current, text, versions)


def capture(root, node):
    require(sha(node.read_bytes()) == NODE_SHA)
    verify(root)
    for path, digest in SPECS.items():
        require(sha((root / path).read_bytes()) == digest)
    metadata, inputs = body(root), list(cases())
    payload = dict(registry=REGISTRY, library=LIBRARY, packageName=PACKAGE,
                   url=URL, body=metadata, cases=inputs, now=NOW)
    with TemporaryDirectory(prefix="renovo-html-cdnjs-") as home:
        (Path(home) / "site").mkdir()
        writes = [f"--allow-fs-write={Path(home) / name}" for name in FILES]
        run = subprocess.run(
            [node, "--permission", "--allow-fs-read=.", f"--allow-fs-read={home}",
             *writes, "--input-type=module", "-e", PROBE],
            cwd=root, env={"PATH": os.environ["PATH"], "TZ": "UTC", "HOME": home,
                           "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(payload).encode(), capture_output=True, timeout=120)
    if run.returncode:
        raise ValueError(run.stderr.decode(errors="replace")[-1800:])
    observed = load(run.stdout)
    try:
        check(inputs, metadata, observed)
    except (ValueError, KeyError, TypeError) as exc:
        raise ValueError(json.dumps(observed)) from exc
    return dict(schema=1, revision=REVISION, node_sha256=NODE_SHA, now=NOW,
                upstream_fixture_sha256=ARCHIVE_SHA, upstream_specs=SPECS, body=metadata,
                cases=inputs, observed=observed, live_registry=False, project_code=False,
                asset_download=False, asset_existence_checked=False, stage=False)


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
                          in_memory_requests=report["requests"])))


if __name__ == "__main__":
    main()
