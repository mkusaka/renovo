"""Verify exact current-locked Pi source branch, graph and disposable Git lifecycle.
No checkout, package install, registry, workflow execution or remote write.
"""
import argparse
import copy
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from best_practices_oracle import PI, equal
from compare import REVISION, load, require
from original_complete_tree_candidates_native_oracle import CATALOG_SHA, fixture, payload
from original_complete_tree_source_oracle import read_prior
from original_complete_tree_full_fixture import checked, git, materialize, object_id
from original_complete_tree_literals_native_oracle import SOURCE_SHA

SOURCE_BASE = 'c6ba46011a6d80355627daa47206300d048e334ebb89e4d0475d2fffb0033879'
SOURCE_TREE = '3cd5ddbb4e79c2ad4f532a863da689af32ea04db3fe5b331b48ce05953b365f4'
LOCAL_BASE = '4a91672b3b07f620b6cc79bcb78150617f0560d9386833b7337480192ea0e9ec'
BRANCH = 'renovate/pin-dependencies'
SELECTED = [('@earendil-works/pi-coding-agent','^1.8.0','1.11.0'),
            ('@types/node','^26.6.11','26.6.12'),('typescript','^7.0.2','7.1.2')]
LOCK_SHA='355ff89ed1c696aaa5c8dec4115de3c5d3801ce65d45d5fc12268d7f2894d3a3'
MANIFEST_SHA='507ad88a1da16f7fccd0e73a99c4ed7e4454e843c94ff818c324cebe2ba791c1'


def sha(s):
    return hashlib.sha256(s.encode()).hexdigest()


def digest_fields(fields):
    h = hashlib.sha256()
    for field in fields:
        raw = field.encode()
        h.update(len(raw).to_bytes(8, 'big'))
        h.update(raw)
    return h.hexdigest()


def compact_hash(obj):
    return sha(json.dumps(obj, ensure_ascii=False, separators=(',', ':')))


def payload_for(project_files, root, tree, prior, case_name):
    catalogs = fixture('catalogs.reference.json', CATALOG_SHA)['results'][PI]
    one = next(c for c in catalogs['cases'] if c['name'] == case_name)
    q = payload(PI, project_files, tree.read_text(), prior,
                (root/'lib/data/monorepo.json').read_text(), one, catalogs['now'])
    # Earlier candidate/literal source oracle used a synthetic shared base.
    # The dedicated actual full-tree receipt must instead refer to the exact
    # original source commit (still distinct from local fixture commit).
    for basis in (q['extraction']['profile']['basis'], q['extraction']['workflow']['basis'],
                  q['observed']['basis'], q['trusted']['policy']['basis']):
        basis['base'] = SOURCE_BASE
    return dict(schema=1, candidate_request=q, local_base=LOCAL_BASE, source_tree=SOURCE_TREE)


def expected(files, request):
    source = fixture('literal-artifacts.reference.json', SOURCE_SHA)['results'][PI]
    current = next(c for c in source['branch_witness'] if c['scenario'] == 'common_currents')
    branch = next(b for b in current['branches'] if b['name'] == BRANCH)
    equal([(m['name'], m['current_value'], m['value']) for m in branch['members']], SELECTED)
    literal = next(b for b in current['source_literal_artifact_witness']if b['branch'] == BRANCH)
    manifest, = literal['changed_files']
    equal(manifest['path'],'package.json')
    before_manifest = files['package.json']; after_manifest=manifest['contents']
    equal([sha(before_manifest),sha(after_manifest)],[manifest['before_sha256'],MANIFEST_SHA])
    before_lock=files['pnpm-lock.yaml']; after_lock=before_lock
    # Independent exact importer-only projection; no source package graph
    # rebuild, archive download or native proposal accepted as its own proof.
    for name, raw, target in SELECTED:
        label = f"'{name}'" if name.startswith('@') else name
        old = f'      {label}:\n        specifier: {raw}\n        version: {target}'
        new = old.replace('specifier: '+raw, 'specifier: '+target)
        require(after_lock.count(old)==1)
        after_lock = after_lock.replace(old,new,1)
    equal(sha(after_lock), LOCK_SHA)
    tool_before,app_before=before_lock.split('\n---\n',1)
    tool_after,app_after=after_lock.split('\n---\n',1)
    equal(tool_before,tool_after)
    equal(app_before.split('\npackages:',1)[1],app_after.split('\npackages:',1)[1])
    config = files['renovate.json5']
    graph_sha = digest_fields(['renovo-original-node-pins-v1','pnpm-lock.yaml',config,before_manifest,before_lock,after_manifest,after_lock,*[x for member in sorted(SELECTED) for x in member]])
    q=request['candidate_request']; observed=copy.deepcopy(q['observed']); trusted=copy.deepcopy(q['trusted']);
    observed['responses'].sort(key=lambda r:(r['key']['datasource'],r['key']['package_name']))
    trusted['policy']['allowed_options'].sort()
    response_sha=compact_hash(observed);trusted_sha=compact_hash(trusted)
    fields = ['renovo-original-pi-locked-pins-v1',SOURCE_BASE,SOURCE_TREE,LOCAL_BASE,BRANCH,response_sha,trusted_sha,graph_sha,sha(config),sha(files['pnpm-workspace.yaml']),sha(before_manifest),sha(before_lock),MANIFEST_SHA,LOCK_SHA,*[x for member in SELECTED for x in member]]
    return dict(schema=1,source_base=SOURCE_BASE,source_tree=SOURCE_TREE,local_base=LOCAL_BASE,source_branch=BRANCH,source_observation_sha256=response_sha,source_trusted_sha256=trusted_sha,graph_projection_sha256=graph_sha,config_sha256=sha(config),workspace_marker_sha256=sha(files['pnpm-workspace.yaml']),original_manifest_sha256=sha(before_manifest),original_lock_sha256=sha(before_lock),candidate_manifest_sha256=MANIFEST_SHA,candidate_lock_sha256=LOCK_SHA,selected=SELECTED,pins=3,repeat_pins=0,review_sha256=digest_fields(fields),exact_current_locked_graph_pins=True,actual_registry_verified=False,whole_artifact_complete=False,remote_stage=False), {'package.json':after_manifest,'pnpm-lock.yaml':after_lock}


def invoke(binary, repo, command, q, *args, valid=True):
    proc=subprocess.run([binary,command,*args],input=json.dumps(q,separators=(',',':')).encode(),env={'PATH':os.environ['PATH']},cwd=repo,capture_output=True,timeout=120)
    if not valid:
        require(proc.returncode!=0 and not proc.stdout);return None
    if proc.returncode or proc.stderr:
        raise ValueError(f'{command}: {proc.stderr.decode(errors="replace")}')
    return load(proc.stdout)


def refs(repo):
    return git(repo,'for-each-ref','--format=%(refname) %(objectname)').decode().splitlines()


def root_state(repo):
    return [git(repo,'rev-parse','HEAD').decode().strip(),
            git(repo,'rev-parse','HEAD^{tree}').decode().strip(),
            git(repo,'ls-files','--stage','-z').hex(),
            hashlib.sha256((repo/'.git/index').read_bytes()).hexdigest(),
            sorted(p.name for p in repo.iterdir() if p.name != '.git')]


def expected_tree(rows, replacements):
    root={}
    for path,row in rows.items():
        parts=path.split('/');parent=root
        for part in parts[:-1]:parent=parent.setdefault(part,{})
        blob=row['sha'] if path not in replacements else object_id('blob',replacements[path].encode(),'sha256')
        parent[parts[-1]]=blob
    def tree_hash(node):
        raw=b''
        for name,value in sorted(node.items(),key=lambda e:e[0].encode()+(b'/'if isinstance(e[1],dict)else b'')):
            mode,sha=('40000',tree_hash(value))if isinstance(value,dict)else ('100644',value)
            raw+=mode.encode()+b' '+name.encode()+b'\0'+bytes.fromhex(sha)
        return object_id('tree',raw,'sha256')
    return tree_hash(root)


def roster(repo, revision):
    out={}
    for line in git(repo,'ls-tree','-r','-z',revision).split(b'\0'):
        if line:
            meta,path=line.split(b'\t');out[path.decode()]=meta.decode()
    return out


def actual(root, tree, public, supplied, binary, observe=None):
    source,rows,files=checked(tree,public)[PI]
    prior=read_prior(supplied)
    q=payload_for(files,root,tree,prior,'common_currents')
    wanted, pair=expected(files,q); digest=wanted['review_sha256']
    with tempfile.TemporaryDirectory(prefix='renovo-original-pi-pin-lifecycle-') as directory:
        repo=Path(directory)
        info=materialize(repo,source,rows,files);equal(info['local_base'],LOCAL_BASE)
        # Populate only index metadata; never check out or execute source.
        git(repo,'read-tree',LOCAL_BASE)
        initial=root_state(repo);equal(initial[:2],[LOCAL_BASE,SOURCE_TREE]);equal(initial[-1],[])
        source_roster=roster(repo,LOCAL_BASE)
        approved=invoke(binary,repo,'verify-original-tree-pins',q)
        equal(approved,wanted)
        exact=invoke(binary,repo,'branch-original-tree-pins',q,digest)
        local=exact['local'];commit=local['commit'];target_tree=git(repo,'rev-parse',commit+'^{tree}').decode().strip()
        equal(target_tree,expected_tree(rows,pair))
        ref='refs/heads/renovo/'+LOCAL_BASE+'/'+target_tree; recovery='refs/renovo/recovery/'+LOCAL_BASE+'/'+target_tree
        equal(exact,dict(source_branch=BRANCH,local=dict(branch=ref.removeprefix('refs/heads/'),commit=commit,created=True),review_sha256=digest,remote_stage=False,whole_artifact_complete=False))
        equal(git(repo,'show','--no-patch','--format=%P',commit).decode().strip(),LOCAL_BASE)
        actual_roster=roster(repo,commit);require(set(actual_roster)==set(source_roster));equal(sorted(k for k in actual_roster if actual_roster[k]!=source_roster[k]),sorted(pair))
        for path,expected_contents in pair.items():
            equal(git(repo,'show',commit+':'+path).decode(),expected_contents)
        equal(git(repo,'show',commit+':pnpm-workspace.yaml').decode(),files['pnpm-workspace.yaml'])
        expected_stage=dict(source_branch=BRANCH,files=2,local_base=LOCAL_BASE,tree=target_tree,commit=commit,review_sha256=digest,reviewed_only=True,remote_stage=False)
        equal(invoke(binary,repo,'stage-check-original-tree-pins',q,digest,target_tree,commit),expected_stage)
        retry=invoke(binary,repo,'branch-original-tree-pins',q,digest);equal(retry['local'],dict(branch=local['branch'],commit=commit,created=False))
        equal(root_state(repo),initial)
        if observe is not None:
            before_observation=refs(repo)
            ordinary_lifecycle=observe(repo,approved,exact,target_tree)
            equal(refs(repo),before_observation);equal(root_state(repo),initial)
        live=refs(repo)
        # Ordinary stale/unsupported scope and mismatched local approval held.
        for variant in ('wrong_base','source_basis','ready_case'):
            wrong=copy.deepcopy(q)
            if variant=='wrong_base':wrong['local_base']=SOURCE_BASE
            elif variant=='source_basis':
                for basis in (wrong['candidate_request']['extraction']['profile']['basis'],wrong['candidate_request']['extraction']['workflow']['basis'],wrong['candidate_request']['observed']['basis'],wrong['candidate_request']['trusted']['policy']['basis']):basis['base']='a'*40
            else:wrong=payload_for(files,root,tree,prior,'all_ready')
            invoke(binary,repo,'verify-original-tree-pins',wrong,valid=False)
            equal(refs(repo),live)
        invoke(binary,repo,'branch-original-tree-pins',q,'0'*64,valid=False);equal(refs(repo),live)
        withdrawn=invoke(binary,repo,'withdraw-original-tree-pins',q,digest,target_tree,commit)
        equal([withdrawn['withdrawn'],withdrawn['restored'],withdrawn['commit']],[True,False,commit])
        retired=refs(repo);require(any(r.startswith(recovery+' ')for r in retired)and not any(r.startswith(ref+' ')for r in retired))
        invoke(binary,repo,'stage-check-original-tree-pins',q,digest,target_tree,commit,valid=False)
        invoke(binary,repo,'branch-original-tree-pins',q,digest,valid=False)
        equal(refs(repo),retired)
        restored=invoke(binary,repo,'restore-original-tree-pins',q,digest,target_tree,commit)
        equal([restored['withdrawn'],restored['restored'],restored['commit']],[False,True,commit]);equal(refs(repo),live)
        equal(invoke(binary,repo,'stage-check-original-tree-pins',q,digest,target_tree,commit),expected_stage)
        equal(root_state(repo),initial)
        # The generic pin path must not accept the original shared marker.
        generic=dict(schema=1,candidate_manifest=pair['package.json'],candidate_lock=pair['pnpm-lock.yaml'])
        invoke(binary,repo,'verify-pnpm-dev-pins',generic,'--head',LOCAL_BASE,'--selected',valid=False)
        equal(refs(repo),live);equal(root_state(repo),initial)
        report=dict(revision=REVISION,source_base=SOURCE_BASE,original_tree=SOURCE_TREE,local_base=LOCAL_BASE,source_branch=BRANCH,verified_pins=3,repeat_pins=0,changed_paths=sorted(pair),unchanged_paths=18,source_manifest_sha256=MANIFEST_SHA,reviewed_lock_sha256=LOCK_SHA,review_sha256=digest,local_candidate_tree=target_tree,create=1,idempotent_retry=1,withdraw_restore=1,stage_checks=2,ordinary_hold_controls=7,head_index_unchanged=True,tool_and_app_graph_unchanged=True,workspace_marker_unchanged=True,actual_registry_verified=False,whole_artifact_complete=False,remote_stage=False)
        if observe is not None:
            report['ordinary_lifecycle']=ordinary_lifecycle
        return report


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root','tree-json','public-root','supplied-source-json','binary'):
        p.add_argument('--'+name,required=True,type=Path)
    a=p.parse_args();print(json.dumps(actual(a.reference_root,a.tree_json,a.public_root,a.supplied_source_json,a.binary.resolve()),indent=2))


if __name__=='__main__':main()
