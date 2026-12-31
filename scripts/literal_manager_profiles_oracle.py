#!/usr/bin/env python3
"""Compare supported canonical Packagist, Bazel and generic Devbox declarations.

The fixture also records known source-identity gaps, without claiming that a
manager name or a bounded numeric lookup is full manager compatibility.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from compare import REVISION, load, require
from ecosystem_literal_oracle import CASES, PROBE
from groups_oracle import verify

KINDS = (
    ("composer","packagist","composer","org/widget"),
    ("bazel-module","bazel","bazel-module","widget"),
    ("devbox","devbox","devbox","widget"),
)
CARETS = (
    ("^0.0.3",["0.0.3","0.0.4","0.1.0","1.0.0"],["^0.1.0","^1.0.0"]),
    ("^0.2.3",["0.2.3","0.2.4","0.3.1","1.0.0"],["^0.3.0","^1.0.0"]),
    ("^1.2.3",["1.2.3","1.2.4","1.3.0","2.0.0"],["^2.0.0"]),
    ("^1.2.3",["1.2.3","2.3.4"],["^2.0.0"]),
    ("^1.2.3",["1.2.3","1.2.4","1.3.0"],[]),
    ("^1.2.3",["1.2.3","1.2.2"],[]),
    ("^1.2.3",["1.2.3"],[]),
    ("^1.2.3",["1.3.0","2.0.0"],["^2.0.0"]),
    ("^1.2.3",[],[]),
)
MISSING_CURRENT = ["composer","packagist","composer","org/widget","^1.2.3",["2.0.0"]]
EXTRACT = r"""
import {init} from './lib/logger/index.ts';
import {GlobalConfig} from './lib/config/global.ts';
import {extractPackageFile as composer} from './lib/modules/manager/composer/extract.ts';
import {extractPackageFile as bazel} from './lib/modules/manager/bazel-module/extract.ts';
import {extractPackageFile as devbox} from './lib/modules/manager/devbox/extract.ts';
import {extractPackageFile as swift} from './lib/modules/manager/swift/extract.ts';
import {extractPackageFile as conan} from './lib/modules/manager/conan/extract.ts';
import {extractPackageFile as elm} from './lib/modules/manager/elm/extract.ts';
import {extractPackageFile as unity} from './lib/modules/manager/unity3d/extract.ts';
await init(); GlobalConfig.set({localDir:process.env.HOME});
const cases=[
 ["composer",await composer(JSON.stringify({require:{"org/widget":"^1.2.3",php:"^8.1"}}),"composer.json")],
 ["bazel",await bazel('bazel_dep(name = "widget", version = "1.2.3")\n',"MODULE.bazel")],
 ["devbox",devbox(JSON.stringify({packages:["widget@1.2.3","nodejs@22.1.0"]}),"devbox.json")],
 ["swift",swift('let package = Package(name: "fixture", dependencies: [\n  .package(url: "https://github.com/org/widget.git", from: "1.2.3"),\n])\n')],
 ["conan",conan("[requires]\nwidget/1.2.3\n")],
 ["elm",elm(JSON.stringify({type:"application","elm-version":"0.19.1",dependencies:{direct:{"elm/core":"1.2.3"},indirect:{}}}),"elm.json")],
 ["unity",unity("m_EditorVersion: 2022.3.11f1\nm_EditorVersionWithRevision: 2022.3.11f1 (abcdef123456)\n")],
];
console.log(JSON.stringify({rows:cases.map(([label,res])=>[label,res?.deps.map(d=>
 [d.depName,d.packageName??d.depName,d.currentValue,d.datasource??null,d.versioning??null])])}));
"""
EXPECTED_IDENTITIES = {
    "rows":[
        ["composer", [["org/widget","org/widget","^1.2.3","packagist",None],
                      ["php","containerbase/php-prebuild","^8.1","github-tags",None]]],
        ["bazel",[["widget","widget","1.2.3","bazel",None]]],
        ["devbox",[["widget","widget","1.2.3","devbox",None],
                   ["nodejs","nodejs","22.1.0","devbox","node"]]],
        ["swift",[["org/widget","org/widget",'from: "1.2.3"',"github-tags",None]]],
        ["conan",[["widget","widget/1.2.3@_/_","1.2.3",None,None]]],
        ["elm",[["elm/core","elm/core","1.2.3","elm-package","elm"],
                ["elm","elm/compiler","0.19.1","github-tags","elm"]]],
        ["unity",[["Unity Editor","m_EditorVersion","2022.3.11f1","unity3d",None],
                  ["Unity Editor","m_EditorVersionWithRevision","2022.3.11f1 (abcdef123456)","unity3d",None]]],
    ]
}


def rows():
    for kind in KINDS:
        for current, releases, expected in CASES:
            yield (*kind,current,releases,expected)
    for current,releases,expected in CARETS:
        yield (*KINDS[0],current,releases,expected)


def run_node(root, home, probe, records=None):
    return subprocess.run(["node","--permission","--allow-fs-read=.",f"--allow-fs-read={home}",
                           "--input-type=module","-e",probe],cwd=root,
                          env={"PATH":os.environ["PATH"],"HOME":home,"LOG_LEVEL":"fatal",
                               "RENOVATE_X_IGNORE_RE2":"true"},
                          input=json.dumps(records).encode() if records is not None else b"",
                          capture_output=True,check=True,timeout=110).stdout


def capture(root):
    verify(root)
    with TemporaryDirectory() as home:
        require(load(run_node(root,home,EXTRACT)) == EXPECTED_IDENTITIES)
        records=[list(row[:-1]) for row in rows()]
        expected=[[sorted(row[-1]),int(not row[-2])] for row in rows()]
        require(len(records)==30 and load(run_node(root,home,PROBE,records))=={"rows":expected})
        # The identical fixed lookup skips a no-satisfier caret instead of
        # advancing from an invented current value.
        negative=PROBE.replace(
            "  if(err||!val||lookups!==1||val.skipReason) throw Error('unexpected literal lookup result');",
            "  if(err||!val||lookups!==1||val.skipReason!=='invalid-value') throw Error('wrong missing-current result');"
        ).replace("  rows.push([val.updates.map(u=>u.newValue).sort(),val.warnings.length]);",
                  "  rows.push([val.skipReason,val.updates?.length??0]);")
        require(load(run_node(root,home,negative,[MISSING_CURRENT]))=={"rows":[["invalid-value",0]]})


def fixture(mode,current):
    if mode=="composer":
        return {"composer.json":json.dumps({"require":{"org/widget":current}})+"\n"}
    if mode=="bazel-module":
        return {"MODULE.bazel":f'bazel_dep(name = "widget", version = "{current}")\n'}
    require(mode=="devbox")
    return {"devbox.json":json.dumps({"packages":["widget@"+current]})+"\n"}


def invoke(binary, command, payload):
    return subprocess.run([binary,*command],env={},input=json.dumps(payload).encode(),
                          capture_output=True,timeout=30)


def replay(binary):
    matches=edits=held=0
    for manager,datasource,versioning,name,current,releases,expected in rows():
        for command,config in (("plan-evidence",{"versioning":versioning}),("plan-renovate-defaults",{})):
            req=dict(config=json.dumps(config),files=fixture(versioning,current),
                     releases={datasource+":"+name:releases})
            proc=invoke(binary,[command],req)
            require(proc.returncode==0 and not proc.stderr)
            report=load(proc.stdout)
            require(report["dependencies"]==1 and report["complete"]==bool(releases))
            groups=report["groups"]
            updates=[u for group in groups for job in group["jobs"] for u in job["updates"]]
            require(all(u["dep"]["manager"]==manager and u["dep"]["name"]==name and
                        u["dep"]["current"]==current for u in updates))
            require(sorted(u["next"] for u in updates)==sorted(expected))
            require(len(report["warnings"])==int(not releases))
            matches+=1
            if command=="plan-evidence":
                for group in groups:
                    update,=[u for job in group["jobs"] for u in job["updates"]]
                    changed=invoke(binary,["patch",group["name"]],req)
                    path,=req["files"]
                    require(changed.returncode==0 and not changed.stderr and load(changed.stdout)==
                            {path:req["files"][path].replace(current,update["next"])})
                    edits+=1
    controls=(
        (fixture("composer","^1.2.3"),"packagist:org/widget",["2.0.0"]),
        ({"composer.json":'{"require":{"org/widget":"1.2.3","php":"^8.1"}}'}, "packagist:org/widget",["1.2.3","2.0.0"]),
        ({"composer.json":'{"repositories":[],"require":{"org/widget":"1.2.3"}}'}, "packagist:org/widget",["1.2.3","2.0.0"]),
        ({**fixture("composer","1.2.3"),"composer.lock":"{}"}, "packagist:org/widget",["1.2.3","2.0.0"]),
        ({**fixture("bazel-module","1.2.3"),".bazelrc":"common --registry=https://registry.example.invalid"}, "bazel:widget",["1.2.3","2.0.0"]),
        ({"devbox.json":'{"packages":["nodejs@22.1.0"]}'}, "devbox:nodejs",["22.1.0","24.0.0"]),
    )
    for files,key,releases in controls:
        p=invoke(binary,["plan-renovate-defaults"],dict(config="{}",files=files,releases={key:releases}))
        require(p.returncode!=0 and not p.stdout)
        held+=1
    require(matches==60 and edits>0 and held==6)
    return dict(native_matches=matches,exact_manifest_edits=edits,scope_holds=held)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("root",type=Path)
    p.add_argument("--binary",type=Path)
    args=p.parse_args()
    try:
        capture(args.root.resolve(strict=True))
        result=dict(revision=REVISION,upstream=30,upstream_missing_current_skip=1,source_identity_profiles=7)
        if args.binary:
            result.update(replay(args.binary.resolve(strict=True)))
        print(json.dumps(result,sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):
        p.exit(1,"Reviewed literal manager profile comparison failed\n")


if __name__=="__main__":
    main()
