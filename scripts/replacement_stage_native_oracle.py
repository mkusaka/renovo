"""Same-basis literal replacement intent; actual current and synthetic collisions."""
import argparse
import base64
import copy
import json
from pathlib import Path
import subprocess
import sys

from best_practices_composite_oracle import PROFILES, ROOT, SOURCES_SHA, NOW, digest
from best_practices_oracle import ESLINT, PI, equal
from compare import REVISION, load, require
from group_merge_oracle import BASE
from public_corpus import read_files
from public_replacements_oracle import CATALOG_SHA256
from replacement_scope_oracle import capture


def request(project,files,rules,recommended,rows):
    lock_path=PROFILES[project]["lock"]
    basis=dict(base=BASE,config_sha256=digest(files["renovate.json5"]),manifest_sha256=digest(files["package.json"]),
        lock_path=lock_path,lock_sha256=digest(files[lock_path]),rules_sha256=digest(rules),recommended_groups_sha256=digest(recommended))
    return dict(schema=1,profile=dict(basis=dict(basis),config=files["renovate.json5"],manifest=files["package.json"],
               lock=files[lock_path],rules=rules,recommended_groups=recommended),observed=dict(basis=dict(basis),origin="synthetic_finite",now=NOW,
               declarations=[dict(dep_type=r["dep_type"],dep_name=r["dep_name"],current_version=r["current"],source=dict(status="observed",url=r["source_url"])) for r in rows]))


def invoke(binary,payload,valid=True):
    proc=subprocess.run([binary,"inspect-best-practices-replacement-stage"],input=json.dumps(payload).encode(),env={},capture_output=True,timeout=15)
    if not valid:require(proc.returncode!=0 and not proc.stdout);return None
    require(proc.returncode==0 and not proc.stderr);return load(proc.stdout)


def integrity():return "sha512-"+base64.b64encode(bytes(range(64))).decode()


def synthetic_files(project,raw,case):
    names=case["names"];section=case["section"];manifest=json.dumps(dict(name="synthetic-review",version="1.0.0",**{section:names}))
    resolved=[]
    for name,decl in names.items():
        target,current=(decl[4:].rsplit('@',1) if decl.startswith('npm:') else (name,decl))
        resolved.append((name,decl,target,case["locked"].get(name,current.lstrip('^~'))))
    if project==ESLINT:
        lock="# synthetic replacement identity review\n# yarn lockfile v1\n\n"
        for name,decl,target,locked in resolved:
            descriptor=f"{name}@{decl}";descriptor=json.dumps(descriptor) if name.startswith('@') else descriptor
            uri=f"https://registry.yarnpkg.com/{target}/-/{target.rsplit('/',1)[-1]}-{locked}.tgz#"+'1'*40
            lock+=f'{descriptor}:\n  version "{locked}"\n  resolved {json.dumps(uri)}\n  integrity {integrity()}\n\n'
    else:
        # Synthetic direct pnpm old lock, no packages executed. Pi source
        # controls here are entirely development declarations.
        require(section=="devDependencies" and all(name==target for name,_,target,_ in resolved))
        lock="lockfileVersion: '9.0'\n\nsettings:\n  autoInstallPeers: true\n  excludeLinksFromLockfile: false\n\nimporters:\n\n  .:\n    devDependencies:\n"
        quote=lambda s:f"'{s}'" if s.startswith('@') else s
        for name,decl,target,locked in sorted(resolved):lock+=f"      {quote(name)}:\n        specifier: {decl}\n        version: {locked}\n"
        lock+="\npackages:\n\n"
        for name,decl,target,locked in sorted(resolved):lock+=f"  {quote(f'{name}@{locked}')}:\n    resolution: {{integrity: {integrity()}}}\n\n"
        lock=lock.rstrip('\n')+'\n\nsnapshots:\n\n'
        for name,decl,target,locked in sorted(resolved):lock+=f"  {quote(f'{name}@{locked}')}: {{}}\n\n"
    return dict(**{"renovate.json5":raw,"package.json":manifest,PROFILES[project]["lock"]:lock})


def rehash(payload,field,text):
    payload["profile"][field]=text
    key=dict(config="config_sha256",manifest="manifest_sha256",lock="lock_sha256",rules="rules_sha256")[field]
    for scope in ("profile","observed"):payload[scope]["basis"][key]=digest(text)


def by_name(report):
    return {(r["entry"]["dep_type"],r["entry"]["dep_name"]):r for r in report["declarations"]}


def safe(report,payload):
    equal(report["basis"],payload["profile"]["basis"]);equal(report["scope"],"pinned_literal_replacement_stage")
    equal(report["literal_replacement_catalog_sha256"],CATALOG_SHA256)
    require(not any(report[k] for k in ("actual_datasource_replacement_metadata_verified","ordinary_selection_verified","full_config_supported","full_repository_plan","artifact_complete","executable")))
    require(all(not r["native_authorized"] for r in report["declarations"]))


def compare_row(actual,source,candidate,co_destination=False):
    equal(actual["entry"]["package_name"],source["package_name"]);equal(actual["entry"]["current"],source["current_value"])
    equal(actual["actual_locked_version"],source["current"]);equal(actual["source_url"],source["source_url"])
    equal(actual["possible_literal_full_rule_indices"],source["possible_literal_rule_indices"])
    selected=actual["replacement"]
    if not source["source"]["replacement_configured"]:
        equal(actual["status"],"no_pinned_replacement");equal(selected,None);return 0
    equal(actual["status"],"pinned_replacement_reviewed");require(selected is not None)
    equal([selected["selection"]["name"],selected["selection"]["version"]],[source["source"]["replacement_name"],source["source"]["replacement_version"]])
    require(set(selected["selection"]["full_matched_indices"])<=set(source["possible_literal_rule_indices"]) and selected["selection"]["full_matched_indices"])
    lookup=[u for u in source["lookup_updates"] if u["type"]=="replacement"];require(len(lookup)==1)
    lookup=lookup[0];equal([selected["source_lookup_proposal"],selected["declared_value"],selected["source_approach"]],[True,lookup["new_value"],"replace"])
    occupied=source["destination_collision"][0]["occupied"]
    equal(selected["destination_already_present"],occupied);equal(selected["source_visible_after_destination_check"],not occupied)
    equal(selected["bounded_source_branch_name"],candidate);equal(selected["destination_shared_by_multiple_old_declarations"],co_destination)
    require(selected["ordinary_eligibility_not_evaluated"] and selected["source_ordinary_can_coexist"] and not selected["actual_target_metadata_verified"] and not selected["full_source_lookup_reachability_verified"] and not selected["executable"])
    holds=selected["authorization_holds"];require("same_old_declaration_ordinary_conflict" in holds)
    equal("existing_destination" in holds,occupied);equal("multiple_old_declarations_share_destination" in holds,co_destination)
    equal("version_unspecified" in holds,source["source"]["replacement_version"] is None)
    return 1


def native(root,public,binary,reference):
    inventory=load((ROOT/"fixtures/public-corpus.json").read_bytes());recommended=(root/"lib/data/monorepo.json").read_text()
    actual_count=synthetic_count=controls=negative=alias_hold=0
    for project,result in reference["results"].items():
        files=read_files(public/project,inventory[project]["files"]);rules=result["raw_rules_text"]
        payload=request(project,files,rules,recommended,result["actual"]);report=invoke(binary,payload);safe(report,payload)
        require(report["old_lock_graph_checked"] and report["finite_pinned_rule_scope_complete"] and report["finite_source_literal_proposal_scope_complete"] and not report["alias_graph_hold"])
        rows=by_name(report)
        for source in result["actual"]:
            row=rows[(source["dep_type"],source["dep_name"])];equal(compare_row(row,source,None),0);actual_count+=1
        expected_peers={r["dep_name"] for r in result["outside"] if r["dep_type"]=="peerDependencies"}
        equal(sorted(r["entry"]["dep_name"] for r in rows.values() if r["status"]=="outside_ordinary_current_scope"),sorted(expected_peers))
        equal(report["outside_engine_keys"],[] if project==ESLINT else ["node"])
        for case in result["controls"]:
            sample=synthetic_files(project,files["renovate.json5"],case)
            p=request(project,sample,rules,recommended,case["candidates"]);out=invoke(binary,p);safe(out,p);controls+=1
            rows=by_name(out)
            if case["id"]=="destination-alias-present":
                require(out["alias_graph_hold"] and not out["old_lock_graph_checked"] and not out["finite_pinned_rule_scope_complete"] and all(r["replacement"] is None for r in rows.values()));alias_hold+=1;continue
            require(out["old_lock_graph_checked"] and not out["alias_graph_hold"])
            missing_sibling=case["id"]=="destination-present"
            equal(out["finite_pinned_rule_scope_complete"],not missing_sibling)
            equal(out["finite_source_literal_proposal_scope_complete"],not missing_sibling)
            by_branch={u["dep_name"]:u["branch"] for u in case["flattened"] if u["type"]=="replacement"}
            for source in case["candidates"]:
                row=rows[(source["dep_type"],source["dep_name"])];synthetic_count+=compare_row(row,source,by_branch.get(source["dep_name"]),case["id"]=="two-old-one-destination")
            if missing_sibling:equal(rows[(case["section"],"@faker-js/faker")]["status"],"held_missing_observation")
        for kind in ("basis","current","missing","source","duplicate","config","rules","lock","url","peer","clock"):
            q=copy.deepcopy(payload)
            if kind=="basis":q["observed"]["basis"]["base"]="b"*40
            elif kind=="current":q["observed"]["declarations"][0]["current_version"]="99.99.99"
            elif kind=="missing":q["observed"]["declarations"].pop(0)
            elif kind=="source":q["observed"]["declarations"][0]["source"]={"status":"unobserved"}
            elif kind=="duplicate":q["observed"]["declarations"].append(q["observed"]["declarations"][0])
            elif kind=="config":rehash(q,"config",q["profile"]["config"]+"\n")
            elif kind=="rules":rehash(q,"rules",q["profile"]["rules"]+" ")
            elif kind=="lock":rehash(q,"lock","malformed lock\n")
            elif kind=="url":q["observed"]["declarations"][0]["source"]["url"]="http://example.invalid"
            elif kind=="peer":q["observed"]["declarations"][0]["dep_type"]="peerDependencies"
            elif kind=="clock":q["observed"]["now"]=253402300800
            if kind in ("missing","source"):
                hold=invoke(binary,q);safe(hold,q);require(not hold["finite_pinned_rule_scope_complete"] and any(r["status"] in ("held_missing_observation","held_unobserved_source") for r in hold["declarations"]))
            else:invoke(binary,q,valid=False)
            negative+=1
    return dict(revision=REVISION,actual_current_comparisons=actual_count,source_scope_controls=controls,native_literal_replacement_comparisons=synthetic_count,
                explicit_alias_graph_holds=alias_hold,negative_controls=negative,source_native_differences=0,artifact_complete=False,executable=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("root",type=Path);p.add_argument("public",type=Path);p.add_argument("--sources",type=Path,default=ROOT/"fixtures/best-practices-audit/public-npm-current-sources.reference.json");p.add_argument("--binary",type=Path,required=True);a=p.parse_args()
    try:print(json.dumps(native(a.root,a.public,a.binary.resolve(strict=True),capture(a.root,a.public,a.sources)),sort_keys=True))
    except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):sys.exit("fixed original replacement stage source/native comparison failed")

if __name__=='__main__':main()
