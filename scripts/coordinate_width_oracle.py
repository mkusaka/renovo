#!/usr/bin/env python3
"""Compare canonical one-to-three component coordinate labels, not synthetic SemVer tags."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from ecosystem_literal_oracle import PROBE
from groups_oracle import verify

# Maven compares trailing zeroes as equal; the pinned lookup retains the last
# input spelling on equal winners. Gradle orders a longer numerical sequence
# above its shorter equivalent. A same-tuple precision increase can get stuck
# in the pinned lookup, so the native narrow profile deliberately holds it.
MAVEN = (
    ("1", ["1","1.0","1.0.0","1.1","1.2.3","2","2.0.0"], ["1.2.3","2.0.0"]),
    ("1.2", ["1.2","1.2.0","1.2.1","1.3","2"], ["1.3","2"]),
    ("1.2", ["1.2.0"], []),
    ("1.2.0", ["1.2"], []),
    ("1.1", ["1.2.0","1.2"], ["1.2"]),
    ("1.1", ["1.2","1.2.0"], ["1.2.0"]),
    ("1.2.0", ["1.3","2"], ["1.3","2"]),
    ("1", ["1.0","1.0.1"], ["1.0.1"]),
    ("0", ["0.0","0.0.1","0.1","1"], ["0.1","1"]),
    ("1.2", [], []),
)
GRADLE = (
    ("1.1", ["1.2.0","1.2"], ["1.2.0"]),
    ("1.1", ["1.2","1.2.0"], ["1.2.0"]),
    ("1.2.0", ["1.2"], []),
    ("1.2.0", ["1.3","2"], ["1.3","2"]),
    ("1", ["1.0.1","1.1"], ["1.1"]),
    ("0", ["0.0.1","0.1","1"], ["0.1","1"]),
    ("1.2", [], []),
)
# These two full source lookups succeed because the larger non-major release
# wins. The reviewed narrow mode still holds a catalog containing a numeric
# equal-width increase; the bounded instrumented run stopped at 1.2 -> 1.2.0.
GRADLE_HELD = (
    ("1", ["1","1.0","1.0.0","1.1","1.2.3","2","2.0.0"], ["1.2.3","2.0.0"]),
    ("1.2", ["1.2","1.2.0","1.2.1","1.3","2"], ["1.3","2"]),
)
NAME = "example:fixture"


def rows():
    for manager, cases in (("maven", MAVEN), ("gradle", GRADLE), ("gradle", GRADLE_HELD)):
        for current, releases, expected in cases:
            yield manager, current, releases, expected, cases is GRADLE_HELD


def source(root):
    verify(root)
    entries = [[m,"maven",m,NAME,c,r] for m,c,r,_,_ in rows()]
    with TemporaryDirectory() as home:
        run = subprocess.run(["node","--permission","--allow-fs-read=.",f"--allow-fs-read={home}",
                              "--input-type=module","-e",PROBE], cwd=root,
                             env={"PATH":os.environ["PATH"],"HOME":home,"LOG_LEVEL":"fatal",
                                  "RENOVATE_X_IGNORE_RE2":"true"},
                             input=json.dumps(entries).encode(),capture_output=True,check=True,timeout=90)
        require(load(run.stdout) == {"rows":[[sorted(e),int(not r)] for _,_,r,e,_ in rows()]})
        # Test the primitive separately (the isolated full lookup above is
        # deliberately not repeated in a required CI step).
        comparator = """import maven from './lib/modules/versioning/maven/index.ts';
import gradle from './lib/modules/versioning/gradle/index.ts';
console.log(JSON.stringify({comparisons:[maven.equals('1.2','1.2.0'),gradle.isGreaterThan('1.2.0','1.2'),
gradle.equals('1.2','1.2.0'),gradle.getPatch('1.2'),gradle.getPatch('1.2.0')]}));"""
        result = subprocess.run(["node","--permission","--allow-fs-read=.", "--input-type=module","-e",comparator],
                                cwd=root,env={"PATH":os.environ["PATH"],"HOME":home},
                                capture_output=True,check=True,timeout=20)
        require(load(result.stdout) == {"comparisons":[True,True,False,0,0]})


def fixture(manager, current, catalog=False):
    if manager == "maven":
        return {"pom.xml": "<project><dependencies><dependency><groupId>example</groupId>"
                "<artifactId>fixture</artifactId><version>"+current+"</version>"
                "</dependency></dependencies></project>\n"}
    if catalog:
        return {"gradle/libs.versions.toml":f'[libraries]\nfixture = "example:fixture:{current}"\n'}
    return {"build.gradle":f"dependencies {{\n  implementation 'example:fixture:{current}'\n}}\n"}


def native(binary):
    matched = held = checked = 0
    for manager, current, releases, expected, hold in rows():
        for variant in (False,True) if manager == "gradle" else (False,):
            for command, cfg in (("plan-evidence", {"versioning":manager}),("plan-renovate-defaults",{})):
                request = dict(config=json.dumps(cfg), files=fixture(manager,current,variant),
                               releases={"maven:"+NAME:releases})
                proc = subprocess.run([binary,command],env={},input=json.dumps(request).encode(),
                                      capture_output=True,timeout=30)
                if hold:
                    require(proc.returncode != 0 and not proc.stdout)
                    held += 1
                    continue
                require(proc.returncode==0 and not proc.stderr)
                report=load(proc.stdout)
                require(report["dependencies"]==1 and report["complete"]==bool(releases))
                all_updates=[u for g in report["groups"] for j in g["jobs"] for u in j["updates"]]
                require(all(u["dep"]["manager"]==manager and u["dep"]["current"]==current
                            and u["next"] in releases for u in all_updates))
                require(sorted(u["next"] for u in all_updates)==sorted(expected))
                require(len(report["warnings"])==int(not releases))
                matched += 1
                if command == "plan-evidence":
                    for group in report["groups"]:
                        update, = [u for j in group["jobs"] for u in j["updates"]]
                        request["config"]=json.dumps(cfg)
                        result=subprocess.run([binary,"patch",group["name"]],env={},input=json.dumps(request).encode(),
                                              capture_output=True,timeout=30,check=True)
                        path, = request["files"]
                        source=request["files"][path]
                        require(not result.stderr and load(result.stdout)=={path:source.replace(current,update["next"])})
                        checked+=1
    # The direct equal-tuple Gradle advance was not shown to terminate in the
    # pinned full lookup; native selection must reject rather than fabricate.
    for variant in (False,True):
        request=dict(config="{versioning:'gradle'}",files=fixture("gradle","1.2",variant),
                     releases={"maven:"+NAME:["1.2.0"]})
        p=subprocess.run([binary,"plan-evidence"],env={},input=json.dumps(request).encode(),capture_output=True,timeout=10)
        require(p.returncode!=0 and not p.stdout)
        held+=1
    require(matched == 48 and held == 10 and checked > 0)
    return dict(native_matches=matched,precision_holds=held,exact_manifest_edits=checked)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--binary",type=Path)
    args=parser.parse_args()
    try:
        source(args.root.resolve(strict=True))
        result=dict(revision=REVISION,upstream=19,primitive_comparisons=5)
        if args.binary:
            result.update(native(args.binary.resolve(strict=True)))
        print(json.dumps(result,sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):
        parser.exit(1,"Maven/Gradle coordinate width comparison failed\n")


if __name__=="__main__":
    main()
