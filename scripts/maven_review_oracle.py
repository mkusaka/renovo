#!/usr/bin/env python3
"""Replay actual Maven metadata/POM status and age against finite reviewed projections."""
import argparse
from copy import deepcopy
from datetime import datetime, timezone
from email.utils import format_datetime
import hashlib
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from groups_oracle import verify

NOW = 1798761600
BASE = "1" * 40
PACKAGE = "org.example:fixture"
ENDPOINT = "https://repo.maven.apache.org/maven2/org/example/fixture"
MANIFEST = ("<project><dependencies><dependency><groupId>org.example</groupId>"
            "<artifactId>fixture</artifactId><version>{current}</version></dependency>"
            "</dependencies></project>\n")
PROBE = r"""
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import {GlobalConfig} from './lib/config/global.ts';
import {HttpError} from './lib/util/http/index.ts';
import {MavenDatasource} from './lib/modules/datasource/maven/index.ts';
import {MAVEN_REPO} from './lib/modules/datasource/maven/common.ts';
import mavenVersion from './lib/modules/versioning/maven/index.ts';
import {checkMinimumReleaseAge} from './lib/util/minimum-release-age.ts';
GlobalConfig.set({localDir:process.env.HOME});
const input=JSON.parse(readFileSync(0,'utf8'));
mock.timers.enable({apis:['Date'],now:input.now*1000});
const rows=[];
for(const scenario of input.cases) {
  const {metadata,poms,trusted}=scenario.request;
  const config={packageName:metadata.package,registryUrl:MAVEN_REPO};
  const expected=new Map(poms.map(p=>[p.endpoint,p]));
  let metadataCalls=0,unexpected=0;
  const observations=new Set();
  const datasource=new MavenDatasource('maven',{
    hostType:'maven',
    getText:async url=>{
      if(url===metadata.endpoint) {
        metadataCalls++;
        return {authorization:false,body:metadata.body,headers:{}};
      }
      const p=expected.get(url);
      if(!p) {unexpected++;throw Error('unexpected intercepted POM');}
      observations.add(url);
      if(p.status!==200) {
        const e=new HttpError('fixed POM response',{},{}); e.response={statusCode:p.status}; throw e;
      }
      return {authorization:false,body:p.body,headers:p.last_modified===null?{}:{'last-modified':p.last_modified}};
    }
  });
  const releases=(await datasource.getReleases(config))?.releases??[];
  const out=[];
  for(const release of releases) {
    const result=await datasource.postprocessRelease(config,release);
    const greater=mavenVersion.isGreaterThan(release.version,scenario.current);
    if(result==='reject') {
      out.push([release.version,true,null,greater,null]); continue;
    }
    const epoch=result.releaseTimestamp?Date.parse(result.releaseTimestamp)/1000:null;
    const age=checkMinimumReleaseAge({
      minimumReleaseAge:trusted.minimum_release_age_seconds+' seconds',
      minimumReleaseAgeBuffer:trusted.minimum_release_age_buffer_seconds+' seconds',
      minimumReleaseAgeBehaviour:trusted.timestamp_required?'timestamp-required':'timestamp-optional'
    },result.releaseTimestamp);
    out.push([release.version,false,epoch,greater,age.isPending]);
  }
  if(metadataCalls!==1 || unexpected || observations.size!==poms.length)
    throw Error('incomplete fixed Maven response roster');
  rows.push(out);
}
console.log(JSON.stringify({rows}));
"""


def digest(raw):
    return hashlib.sha256(raw.encode()).hexdigest()


def date(epoch):
    return format_datetime(datetime.fromtimestamp(epoch, timezone.utc), usegmt=True)


def pom(version, native, elapsed=None, status=200, observed=NOW, last=None, epoch=None):
    last_modified = date(NOW-elapsed) if elapsed is not None else last
    actual_epoch = NOW-elapsed if elapsed is not None else epoch
    body = ("<project><modelVersion>4.0.0</modelVersion><groupId>org.example</groupId>"
            f"<artifactId>fixture</artifactId><version>{version}</version></project>") if status == 200 else ""
    return dict(version=version, endpoint=f"{ENDPOINT}/{version}/fixture-{version}.pom",
                status=status, observed_at=observed, last_modified=last_modified,
                body=body, sha256=digest(body), native=native, epoch=actual_epoch)


def reseal(request):
    request["manifest"]["sha256"] = digest(request["manifest"]["body"])
    request["metadata"]["sha256"] = digest(request["metadata"]["body"])
    for p in request["poms"]:
        p["sha256"] = digest(p["body"])
    t = request["trusted"]
    t["manifest_sha256"] = request["manifest"]["sha256"]
    t["metadata_sha256"] = request["metadata"]["sha256"]
    t["pom_observations_sha256"] = digest(json.dumps([
        [p[k] for k in ("version","endpoint","status","observed_at","last_modified","sha256")]
        for p in request["poms"]
    ], separators=(",",":"),ensure_ascii=False))


def case(label, entries, current="1.0.0", metadata_observed=NOW, age=90, buffer=10, required=True,
         complete=True):
    labels = "".join(f"<version>{p['version']}</version>" for p in entries)
    # Deliberately stale aggregate lastUpdated: the actual source still
    # consults each POM Last-Modified for release age.
    metadata = ("<metadata><groupId>org.example</groupId><artifactId>fixture</artifactId>"
                f"<versioning><versions>{labels}</versions><lastUpdated>20010101000000</lastUpdated>"
                "</versioning></metadata>")
    request = dict(schema=1,base=BASE,manifest=dict(base=BASE,file="pom.xml",body=MANIFEST.format(current=current)),
                   metadata=dict(base=BASE,package=PACKAGE,endpoint=ENDPOINT+"/maven-metadata.xml",status=200,body=metadata),
                   poms=[{k:v for k,v in p.items() if k not in {"native","epoch"}} for p in entries],
                   trusted=dict(base=BASE,now=NOW,metadata_observed_at=metadata_observed,max_response_age_seconds=60,
                                minimum_release_age_seconds=age,minimum_release_age_buffer_seconds=buffer,
                                timestamp_required=required))
    reseal(request)
    def numeric(label):
        return tuple(map(int,label.split("."))) + (0,)*(3-len(label.split(".")))
    threshold = age+buffer if age else 0
    expected_source=[]
    for p in entries:
        greater=numeric(p["version"])>numeric(current)
        rejected=p["status"]==404
        released=p["epoch"]
        pending=None if rejected else bool(threshold and (
            NOW-released < threshold if released is not None else required))
        expected_source.append([p["version"],rejected,released,greater,pending])
    return dict(label=label,current=current,request=request,source=expected_source,
                statuses=[p["native"] for p in entries],epochs=[p["epoch"] for p in entries],
                complete=complete and metadata_observed>=NOW-60)


def profiles():
    old=pom("1.0.0","not_upgrade",1000)
    yield case("exact_age_around_boundary",[old,pom("1.0.1","release_too_young",99),
        pom("1.0.2","eligible",100),pom("1.0.3","eligible",101)])
    yield case("stale_metadata_same_body",[old,pom("1.0.1","eligible",100)],metadata_observed=NOW-61)
    yield case("exact_freshness_boundary",[old,pom("1.0.1","eligible",100)],metadata_observed=NOW-60)
    yield case("old_metadata_omits_target",[old],metadata_observed=NOW-61)
    yield case("stale_pom",[old,pom("1.0.1","stale_observation",101,observed=NOW-61)],complete=False)
    yield case("not_found",[old,pom("1.0.1","not_found",status=404)])
    yield case("unverified_403_retained_by_source",[old,pom("1.0.1","unverified_pom",status=403)],age=0,complete=False)
    yield case("missing_required",[old,pom("1.0.1","missing_timestamp")],complete=False)
    yield case("missing_optional",[old,pom("1.0.1","eligible")],required=False)
    yield case("age_disabled_buffer",[old,pom("1.0.1","eligible")],age=0,buffer=100)
    yield case("future_age",[old,pom("1.0.1","future_release",-1)],complete=False)
    yield case("future_no_age",[old,pom("1.0.1","future_release",-1)],age=0,complete=False)
    yield case("after_observation",[old,pom("1.0.1","future_release",30,observed=NOW-59)],age=1,buffer=0,complete=False)
    yield case("unsupported_valid_source_date",[old,pom("1.0.1","unsupported_timestamp",
        last="2026-12-31T23:58:20Z",epoch=NOW-100)],complete=False)
    yield case("malformed_date",[old,pom("1.0.1","unsupported_timestamp",last="unknown")],complete=False)
    yield case("equal_current_spellings",[pom("1","not_upgrade",1000),old,pom("1.1","eligible",100)])
    yield case("current_missing",[pom("1.0.1","eligible",100)])


def capture(root,cases):
    verify(root)
    with TemporaryDirectory() as home:
        proc=subprocess.run(["node","--permission","--allow-fs-read=.",f"--allow-fs-read={home}",
                             "--input-type=module","-e",PROBE],cwd=root,
                            env={"PATH":os.environ["PATH"],"HOME":home,"LOG_LEVEL":"fatal",
                                 "RENOVATE_X_IGNORE_RE2":"true"},
                            input=json.dumps(dict(now=NOW,cases=cases)).encode(),
                            capture_output=True,check=True,timeout=150)
    actual=load(proc.stdout)
    require(actual=={"rows":[c["source"] for c in cases]})
    return sum(len(c["source"]) for c in cases)


def invoke(binary,value):
    return subprocess.run([binary,"inspect-maven-coordinate-metadata"],env={},
                          input=json.dumps(value).encode(),capture_output=True,timeout=30)


def replay(binary,cases):
    accepted=0
    for c in cases:
        run=invoke(binary,c["request"])
        require(run.returncode==0 and not run.stderr)
        result=load(run.stdout)
        require(result["schema"]==1 and result["base"]==BASE and result["package"]==PACKAGE
                and result["manifest_sha256"]==c["request"]["manifest"]["sha256"]
                and result["metadata_sha256"]==c["request"]["metadata"]["sha256"]
                and result["pom_observations_sha256"]==c["request"]["trusted"]["pom_observations_sha256"]
                and result["current"]==c["current"] and result["projection_complete"]==c["complete"]
                and not result["full_config_supported"] and not result["artifact_complete"] and not result["executable"])
        rows=result["rows"]
        require([r["version"] for r in rows]==[r["version"] for r in c["request"]["poms"]])
        require([r["status"] for r in rows]==c["statuses"])
        for row,epoch,source in zip(rows,c["epochs"],c["request"]["poms"],strict=True):
            require(row["pom_sha256"]==source["sha256"] and row["pom_status"]==source["status"]
                    and row["observed_at"]==source["observed_at"])
            if row["status"] not in {"stale_observation","unsupported_timestamp"}:
                require(row["published_at"]==epoch)
            require(row["reviewed_eligible"]==(c["complete"] and row["status"]=="eligible"))
            accepted+=int(row["reviewed_eligible"])
    negative=[]
    original=cases[0]["request"]
    def bad(change,reseal_request=False):
        value=deepcopy(original);change(value)
        if reseal_request: reseal(value)
        negative.append(value)
    bad(lambda r:r["manifest"].update(body=r["manifest"]["body"]+" "))
    bad(lambda r:r["metadata"].update(endpoint="https://example.invalid/maven-metadata.xml"))
    bad(lambda r:r["metadata"].update(status=503))
    bad(lambda r:r["metadata"].update(body=r["metadata"]["body"].replace("org.example","org.other")),True)
    bad(lambda r:r["metadata"].update(body=r["metadata"]["body"].replace("<versions>","<versions><version>1.0.0</version>")),True)
    bad(lambda r:r["poms"].pop(),True)
    bad(lambda r:r["poms"].reverse(),True)
    bad(lambda r:r["poms"][1].update(endpoint=r["poms"][0]["endpoint"]),True)
    bad(lambda r:r["poms"][1].update(body=r["poms"][1]["body"].replace("org.example","wrong.group")),True)
    bad(lambda r:r["poms"][1].update(observed_at=NOW+1),True)
    bad(lambda r:r["poms"][1].update(status=503),True)
    bad(lambda r:r["trusted"].update(base="2"*40))
    bad(lambda r:r["trusted"].update(minimum_release_age_seconds=2**64-1,minimum_release_age_buffer_seconds=1))
    for value in negative:
        run=invoke(binary,value)
        require(run.returncode==1 and not run.stdout and run.stderr==b"renovo: invalid reviewed Maven metadata\n")
    return dict(native_profiles=len(cases),reviewed_eligible=accepted,negative_controls=len(negative))


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("root",type=Path);p.add_argument("--binary",type=Path)
    args=p.parse_args(); cases=list(profiles())
    result=dict(revision=REVISION,source_profiles=len(cases),source_rows=capture(args.root.resolve(),cases))
    if args.binary: result.update(replay(args.binary.resolve(),cases))
    print(json.dumps(result,sort_keys=True))


if __name__=="__main__": main()
