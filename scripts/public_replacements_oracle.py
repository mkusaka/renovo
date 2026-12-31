"""Compare the pinned literal npm replacement catalog and exact observations."""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

from best_practices_oracle import equal
from compare import REVISION, load, require
from group_merge_oracle import BASE, invoke
from groups_oracle import verify
from public_lifecycle_profile_oracle import read_cases

CATALOG_SHA256="fb3828838bd89e61fa3e318bda8322a0fbe60e3fa2622529488987640ea1eee8"
NAME=re.compile(r"^(?:@[a-z0-9][a-z0-9._-]*/)?[a-z0-9][a-z0-9._-]*$")
STABLE=re.compile(r"^\d+\.\d+\.\d+$")

CATALOG_PROBE=r"""
import {resolveConfigPresets} from './lib/config/presets/index.ts';
function project(config) {
  const rules=config.packageRules.filter(r=>r.matchDatasources?.includes('npm')&&r.replacementName);
  if(rules.some(r=>r.matchDatasources.length!==1||Object.keys(r).some(k=>![
      'description','matchDatasources','matchPackageNames','matchCurrentVersion',
      'replacementName','replacementVersion'].includes(k)))) throw Error('unexpected shape');
  return rules.map(r=>({names:r.matchPackageNames,current:r.matchCurrentVersion??null,
      replacement:r.replacementName,version:r.replacementVersion??null}));
}
const a=project((await resolveConfigPresets({extends:['replacements:all']})).config);
const full=(await resolveConfigPresets({extends:['config:best-practices']})).config;
const b=project(full);
if(JSON.stringify(a)!==JSON.stringify(b) || full.packageRules.some(r=>r.matchDatasources?.includes('npm')&&r.replacementNameTemplate))
  throw Error('different full bundle');
console.log(JSON.stringify({schema:1,rules:a}));
"""

REFERENCE_PROBE=r"""
import json5 from 'json5';
import {getConfig} from './lib/config/defaults.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
let input='';
process.stdin.setEncoding('utf8');
for await(const part of process.stdin) input+=part;
const result=[];
for(const item of JSON.parse(input)){
  const original=json5.parse(item.raw);
  const {config:resolved}=await resolveConfigPresets(original);
  const config=mergeChildConfig(getConfig(),resolved);
  const literal=config.packageRules.filter(r=>r.matchDatasources?.includes('npm')&&r.replacementName);
  if(literal.length!==136) throw Error('different rule inventory');
  const byName=new Map();
  for(const [index,rule] of literal.entries()) for(const name of rule.matchPackageNames) {
    const list=byName.get(name)||[];
    list.push(index); byName.set(name,list);
  }
  const deps=new Map();
  for(const dep of extractPackageJson(JSON.parse(item.manifest),'package.json').deps) {
    normalizeDepNames(dep);
    const key=dep.depType+':'+dep.depName;
    if(deps.has(key)) throw Error('ambiguous declaration');
    deps.set(key,dep);
  }
  const decisions=[];
  for(const obs of item.observations) {
    const dep=deps.get(obs.dep_type+':'+obs.dep_name);
    if(!dep||dep.skipReason||dep.datasource!=='npm'||dep.packageName!==obs.package_name||dep.currentValue!==obs.current)
      throw Error('different declaration');
    const facts={...config,...dep,manager:'npm',packageFile:'package.json',versioning:'npm',
      currentVersion:obs.current_version,lockedVersion:obs.current_version};
    const matched=[];
    const relevant=byName.get(dep.packageName)||[];
    for(const index of relevant) {
      const one=await applyPackageRules({...facts,packageRules:[literal[index]]});
      if(one.replacementName) matched.push(index);
    }
    // All catalog names are exact canonical strings (apart from the
    // explicitly unmatchable historical selector), so irrelevant names
    // cannot match the synthetic canonical package. Preserve rule order.
    const full=await applyPackageRules({...facts,packageRules:item.synthetic?relevant.map(i=>literal[i]):config.packageRules});
    if(Boolean(full.replacementName)!==Boolean(matched.length)) throw Error('inconsistent selector');
    const replacement=matched.length?{name:full.replacementName,version:full.replacementVersion??null,matched_rules:matched}:null;
    decisions.push({status:replacement?(replacement.version===null?'replacement_version_unspecified':'replacement_conflict'):'no_pinned_replacement',
      ordinary_held:Boolean(replacement),replacement});
  }
  result.push({original,decisions});
}
console.log(JSON.stringify({rows:result}));
"""


def node(root,program,request=None,timeout=120):
    proc=subprocess.run(["node","--permission","--allow-fs-read=.","--input-type=module","-e",program],
                        cwd=root,input=json.dumps(request).encode() if request is not None else b"",
                        capture_output=True,check=True,timeout=timeout,
                        env={"PATH":os.environ["PATH"],"RENOVATE_X_IGNORE_RE2":"true","LOG_LEVEL":"fatal"})
    return load(proc.stdout)


def catalog(root):
    verify(root)
    data=node(root,CATALOG_PROBE)
    require(data["schema"]==1 and len(data["rules"])==136)
    require(sum(not NAME.fullmatch(name) for rule in data["rules"] for name in rule["names"])==1)
    require(sum(rule["version"] is None for rule in data["rules"])==2)
    raw=json.dumps(data,sort_keys=True,separators=(",",":"),ensure_ascii=False)
    equal(hashlib.sha256(raw.encode()).hexdigest(),CATALOG_SHA256)
    return raw,data


def versions(condition):
    # Exercise each comparator boundary plus a stable adjacent value.
    result={"0.0.0","99.0.0"}
    for token in re.findall(r"\d+(?:\.\d+){0,2}",condition or ""):
        number=[int(part) for part in token.split(".")]
        a,b,c=(number+[0,0])[:3]
        result.update([f"{a}.{b}.{c}",f"{a}.{b}.{c+1}"])
        if c:
            result.add(f"{a}.{b}.{c-1}")
        elif b:
            result.add(f"{a}.{b-1}.999")
        elif a:
            result.add(f"{a-1}.999.999")
    return result


def matrix(data):
    queries=set()
    for rule in data["rules"]:
        for name in rule["names"]:
            if not NAME.fullmatch(name):
                continue
            for version in versions(rule["current"]):
                for prefix in ("","^","~"):
                    queries.add((name,prefix+version,version))
    # Exact selectors consult the declaration even when its actual locked
    # version differs from the selector inside that declaration.
    queries.update([("typeorm-seeding","^1.6.0","1.7.0"),
                    ("xlsx","~0.18.0","0.18.8")])
    require(len(queries)<4096)
    manifest={}
    observations=[]
    for index,(package,current,version) in enumerate(sorted(queries)):
        local=f"probe-{index:04d}"
        manifest[local]=f"npm:{package}@{current}"
        observations.append(dict(dep_type="dependencies",dep_name=local,package_name=package,
                                 current=current,current_version=version))
    return dict(project="replacement-matrix",raw="{extends:['config:best-practices']}",
                manifest=json.dumps({"dependencies":manifest}),observations=observations,synthetic=True)


def public_profiles(public):
    profiles=[]
    for case in read_cases(public):
        manifest=json.loads(case["manifest"])
        observations=[]
        for section in ("dependencies","devDependencies","optionalDependencies","peerDependencies"):
            for name,declared in manifest.get(section,{}).items():
                if declared.startswith("npm:"):
                    package,current=declared[4:].rsplit("@",1)
                else:
                    package,current=name,declared
                version=current.lstrip("^~")
                if not STABLE.fullmatch(version):
                    continue
                observations.append(dict(dep_type=section,dep_name=name,package_name=package,
                                         current=current,current_version=version))
        require(observations)
        profiles.append(dict(project=case["project"],raw=case["raw"],manifest=case["manifest"],
                             observations=observations,synthetic=False))
    return profiles


def digest(raw):
    return hashlib.sha256(raw.encode()).hexdigest()


def build(case,config,raw_catalog):
    return dict(schema=1,base=BASE,profile=dict(base=BASE,config=config,config_sha256=digest(config),
                manifest=case["manifest"],manifest_sha256=digest(case["manifest"])),
                catalog=raw_catalog,observed=dict(base=BASE,declarations=case["observations"]))


def compare_one(binary,case,row,raw_catalog):
    require(len(case["observations"])==len(row["decisions"]))
    for decision in row["decisions"]:
        require(set(decision)=={"status","ordinary_held","replacement"})
        if decision["replacement"] is None:
            equal(decision,dict(status="no_pinned_replacement",ordinary_held=False,replacement=None))
        else:
            replacement=decision["replacement"]
            require(replacement["matched_rules"]==sorted(set(replacement["matched_rules"])) and replacement["matched_rules"])
            equal(decision["ordinary_held"],True)
            equal(decision["status"],"replacement_version_unspecified" if replacement["version"] is None else "replacement_conflict")
    migration=subprocess.run([binary,"migrate"],input=case["raw"].encode(),env={},capture_output=True,timeout=15,check=True)
    require(not migration.stderr)
    equal(load(migration.stdout),row["original"])
    expected=dict(schema=1,full_config_supported=False,expected_base=BASE,catalog_rules=136,
                  unmatchable_catalog_names=1,checked=len(row["decisions"]),decisions=row["decisions"],executable=False)
    for config in (case["raw"],migration.stdout.decode()):
        equal(invoke(binary,"inspect-best-practices-replacements",build(case,config,raw_catalog)),expected)
    return len(row["decisions"]),sum(decision["ordinary_held"] for decision in row["decisions"])


def negative_probes(binary,case,raw_catalog):
    valid=build(case,case["raw"],raw_catalog)
    bad=[]
    for section,field,value in [
        (None,"catalog",raw_catalog+" "),
        ("profile","base","b"*40),("profile","config_sha256","0"*64),
        ("profile","manifest_sha256","0"*64),("observed","base","b"*40),
    ]:
        state=copy.deepcopy(valid)
        (state if section is None else state[section])[field]=value
        bad.append(state)
    for field,value in [("current_version","0.0.0"),("current","1.0.0|unsafe"),
                        ("package_name","react-query/devtools"),("dep_name","not-observed")]:
        state=copy.deepcopy(valid)
        state["observed"]["declarations"][0][field]=value
        bad.append(state)
    state=copy.deepcopy(valid)
    state["observed"]["declarations"].append(state["observed"]["declarations"][0])
    bad.append(state)
    state=copy.deepcopy(valid)
    del state["observed"]["declarations"][0]["current_version"]
    bad.append(state)
    for state in bad:
        result=subprocess.run([binary,"inspect-best-practices-replacements"],input=json.dumps(state).encode(),
                              env={},capture_output=True,timeout=20)
        require(result.returncode==1 and not result.stdout and
                result.stderr==b"renovo: invalid or unsupported npm replacement inspection\n")
    return len(bad)


def compare(root,binary,public,raw_catalog,data):
    profiles=[*public_profiles(public),matrix(data)]
    rows=node(root,REFERENCE_PROBE,profiles,timeout=300)["rows"]
    expected_coverage={index for index,rule in enumerate(data["rules"]) if any(NAME.fullmatch(name) for name in rule["names"])}
    actual_coverage={index for decision in rows[-1]["decisions"] if decision["replacement"]
                     for index in decision["replacement"]["matched_rules"]}
    equal(sorted(actual_coverage),sorted(expected_coverage))
    equal(len(actual_coverage),135)
    results=[compare_one(binary,case,row,raw_catalog) for case,row in zip(profiles,rows,strict=True)]
    require(all(held==0 for _,held in results[:-1]))
    return dict(revision=REVISION,catalog_rules=136,covered_canonical_rules=len(actual_coverage),public_configs=2,
                matrix_declarations=results[-1][0],public_declarations=sum(count for count,_ in results[:-1]),
                decisions=sum(count for count,_ in results)*2,held=sum(held for _,held in results)*2,
                versionless_holds=2*sum(decision["status"]=="replacement_version_unspecified"
                                        for row in rows for decision in row["decisions"]),
                rejected_tamper_probes=negative_probes(binary,profiles[0],raw_catalog),
                unmatchable_catalog_names=1,different=0)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root",type=Path)
    parser.add_argument("--binary",type=Path)
    parser.add_argument("--public",type=Path)
    parser.add_argument("--catalog-only",action="store_true")
    args=parser.parse_args()
    try:
        raw,data=catalog(args.root)
        if args.catalog_only:
            require(args.binary is None and args.public is None)
            sys.stdout.write(raw)
        else:
            require(args.binary is not None and args.public is not None)
            print(json.dumps(compare(args.root,args.binary.resolve(strict=True),args.public,raw,data),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):
        sys.exit("Pinned npm replacement comparison failed or unavailable")
