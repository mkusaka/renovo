"""Compare pinned Maven/Gradle metadata age and stale-content decisions offline.

Synthetic observations are explicit; the native version decoder is not a
fetch/cache freshness oracle. No registry request or hosted service is used.
"""
import argparse
from datetime import datetime, timezone
from email.utils import format_datetime
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from compare import REVISION, load, normalize, require
from groups_oracle import verify


NOW = 1798761600  # 2027-01-01T00:00:00Z; never machine wall clock.
PACKAGE = "org.example:age-fixture"
MANAGER = {
    "maven": dict(name=PACKAGE, datasource="maven", file="pom.xml",
                  current="1.0.0", target="1.0.1"),
    "gradle": dict(name=PACKAGE, datasource="maven", file="gradle/libs.versions.toml",
                   current="1.0.0", target="1.0.1"),
    "gradle-wrapper": dict(name="gradle", datasource="gradle-version",
                           file="gradle/wrapper/gradle-wrapper.properties",
                           current="8.5.0", target="8.5.1"),
}
FILES = {
    "pom.xml": """<project><modelVersion>4.0.0</modelVersion>
<groupId>org.example</groupId><artifactId>fixture</artifactId><version>0.1.0</version>
<dependencies><dependency><groupId>org.example</groupId><artifactId>age-fixture</artifactId>
<version>1.0.0</version></dependency></dependencies></project>""",
    "gradle/libs.versions.toml": """[versions]
fixture = "1.0.0"
[libraries]
fixture = { module = "org.example:age-fixture", version.ref = "fixture" }
""",
    "gradle/wrapper/gradle-wrapper.properties":
        "distributionUrl=https\\://services.gradle.org/distributions/gradle-8.5.0-bin.zip\n",
}
POLICY = dict(groupSingleUpdates=True, minimumReleaseAge="90 seconds",
              minimumReleaseAgeBuffer="10 seconds", packageRules=[
                  dict(matchManagers=[manager], matchPackageNames=[dep["name"]],
                       groupName=manager) for manager, dep in MANAGER.items()
              ])
# Last-Modified of Maven metadata and lastUpdated within its body deliberately
# vary independently from the candidate POM date. A stale body can omit a
# release; an old observation of an unchanged body is not a different version age.
CASES = (
    ("inside", True, 99, False),
    ("boundary", True, 100, False),
    ("outside", True, 101, False),
    ("null-age", True, None, False),
    ("future-release", True, -1, False),
    ("old-inside", True, 99, True),
    ("old-boundary", True, 100, True),
    ("old-outside", True, 101, True),
    ("old-missing-age", True, None, True),
    ("old-missing-release", False, None, True),
)
REGISTRY = "https://example.invalid/"  # intercepted by injected mocks (not network).
PROBE = """
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig,mergeChildConfig} from './lib/config/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {MavenDatasource} from './lib/modules/datasource/maven/index.ts';
import {GradleVersionDatasource} from './lib/modules/datasource/gradle-version/index.ts';
import mavenVersion from './lib/modules/versioning/maven/index.ts';
import gradleVersion from './lib/modules/versioning/gradle/index.ts';
import {extractPackage} from './lib/modules/manager/maven/extract.ts';
import {extractAllPackageFiles as extractGradle} from './lib/modules/manager/gradle/extract.ts';
import {extractPackageFile as extractWrapper} from './lib/modules/manager/gradle-wrapper/extract.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {resolveUpdateTypeConfig} from './lib/workers/repository/process/lookup/filter-checks.ts';
import {filterVersions} from './lib/workers/repository/process/lookup/filter.ts';
import {checkMinimumReleaseAge} from './lib/util/minimum-release-age.ts';

GlobalConfig.set({localDir:process.env.HOME});
const {now,files,managers,policy,cases,registry}=JSON.parse(readFileSync(0,'utf8'));
mock.timers.enable({apis:['Date'],now:now*1000});
const config=mergeChildConfig(getConfig(),policy);
const deps={};
for(const [manager,identity] of Object.entries(managers)){
  const {file,name,datasource,current}=identity;
  const body=files[file];
  const found=(manager==='maven'?extractPackage(body,file,{}):
               manager==='gradle'?(await extractGradle({},[file]))[0]:extractWrapper(body)).deps
      .filter(dep=>dep.depName===name);
  if(found.length!==1) throw Error('unexpected extraction');
  const [dep]=found;
  normalizeDepNames(dep);
  if(dep.skipReason||dep.datasource!==datasource||dep.currentValue!==current||
     dep.packageName!==name) throw Error('unexpected declaration identity');
  deps[manager]=await resolveUpdateTypeConfig(
      {...getManagerConfig(config,manager),...dep,manager,packageFile:file},'patch');
}
const mavenName=managers.maven.name;
const mavenConfig={packageName:mavenName,registryUrl:registry};
const gradleConfig={packageName:managers['gradle-wrapper'].name,registryUrl:registry};
const path=registry+'org/example/age-fixture/';
const pom='<project><modelVersion>4.0.0</modelVersion><groupId>org.example</groupId></project>';
const rows=[];
for(const scenario of cases){
  const maven=new MavenDatasource('maven',{
    hostType:'maven',
    getText:async (url)=>{
      if(url===path+'maven-metadata.xml') return {
        authorization:false,body:scenario.mavenXml,
        headers:{'last-modified':scenario.metadataModified}
      };
      if(url===path+'1.0.0/age-fixture-1.0.0.pom') return {
        authorization:false,body:pom,headers:{'last-modified':scenario.currentModified}
      };
      if(url===path+'1.0.1/age-fixture-1.0.1.pom' && scenario.present) return {
        authorization:false,body:pom,headers:scenario.targetModified===null?{}:
                    {'last-modified':scenario.targetModified}
      };
      throw Error('Unexpected intercepted Maven request');
    },
  });
  const gradle=new GradleVersionDatasource();
  gradle.http={getJson:async (url,opts,schema)=>{
    if(url!==registry) throw Error('Unexpected intercepted Gradle request');
    return {body:schema.parse(scenario.gradleReleases),
            headers:{'last-modified':scenario.metadataModified}};
  }};
  const mv=await maven.getReleases(mavenConfig);
  const gv=await gradle._getReleases(gradleConfig);
  if(!mv?.releases?.length || !gv?.releases?.length) throw Error('unexpected source releases');
  const mavenReleases=mv.releases;
  const gradleReleases=gv.releases;
  // Actual per-version Maven postprocessing, never aggregate lastUpdated.
  for(const release of mavenReleases){
    const processed=await maven.postprocessRelease(mavenConfig,release);
    if(processed==='reject'||typeof processed!=='object') throw Error('unexpected rejection');
  }
  const observations={
    maven:mavenReleases.map(release=>({version:release.version,
      epoch:release.releaseTimestamp?Date.parse(release.releaseTimestamp)/1000:null})),
    gradle:gradleReleases.map(release=>({version:release.version,
      epoch:release.releaseTimestamp?Date.parse(release.releaseTimestamp)/1000:null}))
  };
  const output={observations,groups:[],missing:[]};
  for(const [manager,dep] of Object.entries(deps)){
    const {name,datasource,file,current,target}=managers[manager];
    const releases=manager==='gradle-wrapper'?gradleReleases:mavenReleases;
    const api=manager==='gradle-wrapper'?gradleVersion:mavenVersion;
    const candidates=filterVersions(dep,current,scenario.present?target:current,releases,api);
    if(candidates.length===0) continue;
    if(candidates.length!==1||candidates[0].version!==target) throw Error('unexpected candidate');
    const {isPending,hasTimestamp}=checkMinimumReleaseAge(dep,candidates[0].releaseTimestamp);
    if(isPending){
      if(!hasTimestamp)output.missing.push(datasource+':'+name);
      continue;
    }
    output.groups.push({name:dep.groupName,updates:[{dep:{manager,datasource,name,current,file},next:target}]});
  }
  rows.push(output);
}
console.log(JSON.stringify({rows}));
"""


def utc(epoch):
    return datetime.fromtimestamp(epoch, timezone.utc)


def cases():
    for label, present, elapsed, old in CASES:
        metadata_epoch = NOW - (86400 if old else 30)
        target_epoch = None if elapsed is None else NOW - elapsed
        versions = ["1.0.0", "1.0.1"] if present else ["1.0.0"]
        nodes = "".join(f"<version>{version}</version>" for version in versions)
        metadata = ("<metadata><groupId>org.example</groupId><artifactId>age-fixture</artifactId>"
                    f"<versioning><versions>{nodes}</versions><lastUpdated>"
                    f"{utc(metadata_epoch):%Y%m%d%H%M%S}</lastUpdated></versioning></metadata>")
        gradle = [dict(version="8.5.0", buildTime=utc(NOW - 864000).strftime("%Y%m%d%H%M%S+0000"))]
        if present:
            row = dict(version="8.5.1")
            if target_epoch is not None:
                row["buildTime"] = utc(target_epoch).strftime("%Y%m%d%H%M%S+0000")
            gradle.append(row)
        yield dict(label=label, present=present, mavenXml=metadata,
                   metadataModified=format_datetime(utc(metadata_epoch), usegmt=True),
                   currentModified=format_datetime(utc(NOW - 864000), usegmt=True),
                   targetModified=None if target_epoch is None else
                   format_datetime(utc(target_epoch), usegmt=True),
                   gradleReleases=gradle, expected_epoch=target_epoch)


def capture(root, scenarios):
    verify(root)
    with TemporaryDirectory() as scratch:
        for file, body in FILES.items():
            path = Path(scratch) / file
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(body)
        proc = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={scratch}",
             "--input-type=module", "-e", PROBE], cwd=root,
            input=json.dumps(dict(now=NOW, files=FILES, managers=MANAGER, policy=POLICY,
                                  cases=scenarios, registry=REGISTRY)).encode(),
            env={"PATH": os.environ["PATH"], "HOME": scratch, "TZ": "UTC",
                 "LOG_LEVEL": "fatal", "RENOVATE_X_IGNORE_RE2": "true"},
            capture_output=True, check=True, timeout=120)
    result = load(proc.stdout)
    require(set(result) == {"rows"} and len(result["rows"]) == len(scenarios))
    return result["rows"]


def check_source(scenarios, reference):
    for scenario, source in zip(scenarios, reference, strict=True):
        expected = scenario["expected_epoch"]
        for kind, current, target in [("maven", "1.0.0", "1.0.1"),
                                      ("gradle", "8.5.0", "8.5.1")]:
            rows = source["observations"][kind]
            require(rows[0] == dict(version=current, epoch=NOW - 864000))
            require(rows[1:] == ([dict(version=target, epoch=expected)] if scenario["present"] else []))
        eligible = scenario["present"] and expected is not None and NOW - expected >= 100
        expected_groups = [
            dict(name=manager, updates=[dict(dep=dict(manager=manager,
                 datasource=dep["datasource"], name=dep["name"], current=dep["current"],
                 file=dep["file"]), next=dep["target"])])
            for manager, dep in MANAGER.items()
        ] if eligible else []
        missing = scenario["present"] and expected is None
        expected_missing = [dep["datasource"] + ":" + dep["name"]
                            for dep in MANAGER.values()] if missing else []
        require(source["groups"] == expected_groups)
        require(source["missing"] == expected_missing)


def replay(binary, scenarios, reference):
    def run(args, data):
        result = subprocess.run([binary, *args], input=data, env={}, capture_output=True,
                                check=True, timeout=15)
        require(not result.stderr)
        return json.loads(result.stdout)

    for scenario, source in zip(scenarios, reference, strict=True):
        releases = {}
        dates = {}
        for kind, datasource, name, body in [
            ("maven", "maven", PACKAGE, scenario["mavenXml"].encode()),
            ("gradle", "gradle-version", "gradle", json.dumps(scenario["gradleReleases"]).encode()),
        ]:
            key = datasource + ":" + name
            observed = source["observations"][kind]
            version_list = sorted(row["version"] for row in observed)
            require(run(["releases-for", datasource, name], body) == version_list)
            planned = run(["releases-for-plan", datasource, name], body)
            require(sorted(planned) == version_list)
            releases[key] = planned
            # Explicit trusted observation boundary. The native decoder itself
            # returns only version names; missing dates are not fabricated.
            dates[key] = {row["version"]: row["epoch"] for row in observed if row["epoch"] is not None}
        snapshot = dict(files=FILES, config=json.dumps(POLICY), releases=releases,
                        time=dict(now=NOW, published=dates))
        result = run(["plan"], json.dumps(snapshot).encode())
        expected_report = dict(schema=1, groups=source["groups"], warnings=[
            f"{key}: missing release timestamp" for key in sorted(set(source["missing"]))
        ])
        require(normalize(result, reference=False, require_checked_files=True) ==
                normalize(expected_report, reference=True))
    return dict(revision=REVISION, scenarios=len(scenarios), native_plan_decisions=len(scenarios)*3,
                native_decoders=len(scenarios)*4, external_requests=0, different=0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="prepared pinned Renovate checkout")
    parser.add_argument("--binary", required=True, type=Path)
    args = parser.parse_args()
    try:
        scenarios = list(cases())
        reference = capture(args.root, scenarios)
        check_source(scenarios, reference)
        print(json.dumps(replay(args.binary.resolve(strict=True), scenarios, reference)))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Maven/Gradle age comparison failed or unavailable")


if __name__ == "__main__":
    main()
