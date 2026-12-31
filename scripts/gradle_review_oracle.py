"""Compare the reviewed Gradle metadata projection with fixed actual source.

The source provides candidates, deprecation and timestamps. The native
read-only projection has additional explicit evidence/freshness boundaries,
not a claim about Renovate cache or hosted behavior.
"""
import argparse
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

from compare import REVISION, load, require
from groups_oracle import verify

BASE = "1" * 40
NOW = 1798761600
FILE = "gradle/wrapper/gradle-wrapper.properties"
STAMP = re.compile(r"[0-9]{14}[+-][0-9]{4}")
VERSION = re.compile(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)")
ENDPOINT = "https://services.gradle.org/versions/all"
PROBE = """
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import {GradleVersionDatasource} from './lib/modules/datasource/gradle-version/index.ts';
import gradleVersion from './lib/modules/versioning/gradle/index.ts';
import {filterVersions} from './lib/workers/repository/process/lookup/filter.ts';
import {checkMinimumReleaseAge} from './lib/util/minimum-release-age.ts';
const input=JSON.parse(readFileSync(0,'utf8'));
mock.timers.enable({apis:['Date'],now:input.now*1000});
const rows=[];
for(const scenario of input.cases){
  const datasource=new GradleVersionDatasource();
  const endpoint='https://example.invalid/';
  datasource.http={getJson:async (url,opts,schema)=>{
    if(url!==endpoint) throw Error('Unexpected intercepted Gradle request');
    return {body:schema.parse(scenario.releases)};
  }};
  const releases=(await datasource._getReleases({registryUrl:endpoint}))?.releases??[];
  const equal=releases.filter(row=>gradleVersion.equals(row.version,scenario.current));
  const candidates=filterVersions({ignoreUnstable:true,ignoreDeprecated:scenario.ignore},
      scenario.current,scenario.current,releases,gradleVersion);
  const policy={
    minimumReleaseAge:scenario.age+' seconds',
    minimumReleaseAgeBuffer:scenario.buffer+' seconds',
    minimumReleaseAgeBehaviour:scenario.required?'timestamp-required':'timestamp-optional'
  };
  rows.push({
    current:equal.map(row=>({version:row.version,deprecated:!!row.isDeprecated,
                           stable:gradleVersion.isStable(row.version)})),
    releases:releases.map(row=>({version:row.version,deprecated:!!row.isDeprecated,
       epoch:row.releaseTimestamp?Date.parse(row.releaseTimestamp)/1000:null})),
    candidates:candidates.map(row=>({version:row.version,
       ...checkMinimumReleaseAge(policy,row.releaseTimestamp)}))
  });
}
console.log(JSON.stringify({rows}));
"""


def stamp(epoch, offset=0):
    local = datetime.fromtimestamp(epoch + offset * 60, timezone.utc).strftime("%Y%m%d%H%M%S")
    sign = "+" if offset >= 0 else "-"
    return f"{local}{sign}{abs(offset)//60:02d}{abs(offset)%60:02d}"


def release(version, elapsed=None, offset=0, **flags):
    row = dict(version=version, **flags)
    if elapsed is not None:
        row["buildTime"] = stamp(NOW - elapsed, offset)
    return row


def profiles(root):
    def case(label, releases, **options):
        result = dict(label=label, releases=releases, current="8.5.0", observed=NOW,
                      max_age=60, age=90, buffer=10, required=True, ignore=True)
        result.update(options)
        return result

    current = release("8.5.0", 864000)
    old = release("8.5.1", 3700)
    broken = release("8.5.1", 100, broken=True)
    yield case("age-deprecation-channels", [
        current, broken, release("8.5.2", 99, 120), release("8.5.3", 100, 660),
        release("8.5.4", 101, -240), release("9.0.0", 200, snapshot=True),
        release("9.1.0", 200, nightly=True, broken=True),
    ])
    yield case("ignore-deprecated-disabled", [current, broken], ignore=False)
    yield case("deprecated-current", [dict(current, broken=True), broken])
    yield case("missing-current", [broken])
    yield case("aliased-current", [release("08.5.0", 1000, broken=True), broken])
    yield case("multiple-equivalent-current", [
        release("8-5-0", 1000, broken=True), current, broken])
    yield case("excluded-current", [dict(current, snapshot=True), broken])
    yield case("fresh-response-boundary", [current, old], observed=NOW - 60)
    yield case("stale-response-boundary", [current, old], observed=NOW - 61)
    yield case("after-observation", [current, release("8.5.1", 30)],
               observed=NOW - 60, age=1, buffer=0)
    yield case("old-body-missing-target", [current], observed=NOW - 61)
    yield case("missing-required-time", [current, release("8.5.1")])
    yield case("missing-optional-time", [current, release("8.5.1")], required=False)
    yield case("age-disabled", [current, release("8.5.1")], age=0, buffer=100)
    yield case("future-time", [current, release("8.5.1", -1)])
    yield case("future-without-age", [current, release("8.5.1", -1)], age=0, buffer=0)
    yield case("unparseable-and-out-of-window", [
        current, dict(version="8.5.1", buildTime="20260230000000+0000"),
        dict(version="8.5.2", buildTime="20000101000000+0000"),
        release("8.5.3", -86400),
        dict(version="8.5.4", buildTime="2026-12-31T23:58:20.000Z"),
    ])
    fixture = root / "lib/modules/datasource/gradle-version/__fixtures__/all.json"
    # This is the pinned upstream test data, not an external registry request.
    rows = json.loads(fixture.read_bytes())
    require(isinstance(rows, list) and len(rows) == 11)
    yield case("fixed-upstream-all-fixture", rows, current="0.9.1")


def capture(root, cases):
    verify(root)
    proc = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(dict(now=NOW, cases=cases)).encode(),
        env={"PATH": os.environ["PATH"], "TZ": "UTC", "LOG_LEVEL": "fatal", "RENOVATE_X_IGNORE_RE2": "true"},
        capture_output=True, check=True, timeout=120)
    result = load(proc.stdout)
    require(set(result) == {"rows"} and len(result["rows"]) == len(cases))
    return result["rows"]


def version(raw):
    if VERSION.fullmatch(raw):
        parts = tuple(map(int, raw.split(".")))
        if max(parts) < 2**64:
            return parts
    return None


def datetime_from_feed(raw):
    if raw is None:
        return "missing", None
    if not STAMP.fullmatch(raw) or int(raw[15:17]) > 14 or (
            int(raw[15:17]) == 14 and raw[17:] != "00") or int(raw[17:]) > 59:
        return "unsupported", None
    try:
        epoch = int(datetime.strptime(raw, "%Y%m%d%H%M%S%z").timestamp())
    except ValueError:
        return "unsupported", None
    if epoch <= 946684800 or epoch >= NOW + 86400:
        return "out_of_window", None
    return "parsed", epoch


def expected(case, reference):
    current = reference["current"]
    present = bool(current)
    require(all(row["stable"] for row in current))  # exact numeric equivalence.
    release_by_name = {row["version"]: row for row in reference["releases"]}
    candidates = {row["version"]: row for row in reference["candidates"]}
    fresh = NOW - case["observed"] <= case["max_age"]
    complete = fresh and len(current) == 1
    rows = []
    for raw in case["releases"]:
        name = raw["version"]
        snapshot = raw.get("snapshot", False)
        nightly = raw.get("nightly", False)
        deprecated = raw.get("broken", False)
        excluded = snapshot or nightly
        date_kind, date = datetime_from_feed(raw.get("buildTime"))
        after = date is not None and date > case["observed"]
        if not excluded and after:
            complete = False
        if excluded:
            require(name not in release_by_name)
            status = "channel_excluded"
        else:
            source_release = release_by_name[name]
            require(source_release["deprecated"] == deprecated)
            if date_kind != "unsupported":  # alternate valid upstream formats intentionally held.
                require(source_release["epoch"] == date)
            if version(name) is None:
                status = "unsupported_version"
                complete = False
            elif version(name) <= version(case["current"]):
                require(name not in candidates)
                status = "not_upgrade"
            elif name not in candidates:
                require(case["ignore"] and present and not current[0]["deprecated"] and deprecated)
                status = "deprecated_target"
            elif date_kind in ("unsupported", "out_of_window"):
                status = "timestamp_unsupported"
                complete = False
            elif date is not None and date > NOW:
                status = "future_release"
                # Without a minimum age upstream can allow a future date;
                # reviewed time evidence still must not claim readiness.
                require(candidates[name]["isPending"] == (case["age"] > 0))
            elif candidates[name]["isPending"]:
                if candidates[name]["hasTimestamp"]:
                    status = "release_too_young"
                else:
                    status = "missing_timestamp"
                    complete = False
            else:
                status = "eligible"
        rows.append(dict(version=name, deprecated=deprecated, snapshot=snapshot, nightly=nightly,
                         timestamp=date_kind, published_at=date, after_observation=after, status=status))
    for row in rows:
        row["reviewed_eligible"] = complete and row["status"] == "eligible"
    return dict(current=dict(declaration=case["current"], matched_version=current[0]["version"] if present else None,
                             matching_releases=len(current), present=present,
                             stable=current[0]["stable"] if present else None,
                             deprecated=current[0]["deprecated"] if present else None),
                response_fresh=fresh, projection_complete=complete, rows=rows)


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()


def request(case):
    manifest = ("distributionUrl=https\\://services.gradle.org/distributions/gradle-"
                + case["current"] + "-bin.zip\n")
    body = json.dumps(case["releases"], separators=(",", ":"))
    return dict(schema=1, base=BASE,
                manifest=dict(base=BASE, file=FILE, contents=manifest, sha256=digest(manifest)),
                metadata=dict(base=BASE, datasource="gradle-version", package="gradle",
                              endpoint=ENDPOINT, body=body, sha256=digest(body)),
                trusted=dict(base=BASE, manifest_sha256=digest(manifest), metadata_sha256=digest(body),
                             observed_at=case["observed"], now=NOW, max_response_age_seconds=case["max_age"],
                             minimum_release_age_seconds=case["age"], minimum_release_age_buffer_seconds=case["buffer"],
                             timestamp_required=case["required"], ignore_deprecated=case["ignore"]))


def replay(binary, cases, references):
    decisions = reviewed = incomplete = 0
    for case, reference in zip(cases, references, strict=True):
        req = request(case)
        proc = subprocess.run([binary, "inspect-gradle-version-metadata"],
                              input=json.dumps(req).encode(), capture_output=True, check=True, timeout=15, env={})
        require(not proc.stderr)
        actual = load(proc.stdout)
        result = expected(case, reference)
        expected_report = dict(schema=1, base=BASE, datasource="gradle-version", package="gradle",
                               manifest_sha256=req["manifest"]["sha256"], metadata_sha256=req["metadata"]["sha256"],
                               observed_at=case["observed"], now=NOW, response_age_seconds=NOW-case["observed"],
                               max_response_age_seconds=case["max_age"], ignore_deprecated=case["ignore"],
                               timestamp_required=case["required"],
                               effective_minimum_release_age_seconds=case["age"]+case["buffer"] if case["age"] else 0,
                               full_config_supported=False, executable=False, artifact_complete=False, **result)
        require(actual == expected_report)
        decisions += len(result["rows"])
        reviewed += sum(row["reviewed_eligible"] for row in result["rows"])
        incomplete += not result["projection_complete"]
    return dict(revision=REVISION, profiles=len(cases), release_decisions=decisions,
                reviewed_eligible=reviewed, incomplete_profiles=incomplete, different=0,
                writes=0, external_requests=0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        cases = list(profiles(args.root))
        references = capture(args.root, cases)
        print(json.dumps(replay(args.binary.resolve(strict=True), cases, references)))
    except (OSError, KeyError, ValueError, TypeError, subprocess.SubprocessError):
        sys.exit("Gradle reviewed metadata comparison failed or unavailable")


if __name__ == "__main__":
    main()
