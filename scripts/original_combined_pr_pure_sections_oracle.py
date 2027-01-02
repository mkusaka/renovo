"""Independent pure PR section observations, not full static or live bodies.

Fixed ordinary source candidate only. The section helpers do not invoke the
full-body, warning/release-enrichment, platform, worker, publication or any
external operation. Source observations do not admit unsupported Groups.
"""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
from best_practices_oracle import equal
from compare import REVISION, require
from original_complete_tree_candidates_native_oracle import SOURCE_SHA, fixture
from original_complete_tree_source_oracle import SUPPLIED_SOURCE_SHA, TREE_SHA, capture, read_prior

ROOT=Path(__file__).resolve().parents[1]
PRESENTATION_SHA='d307de8efe642070c21327208f8e4c3f58de12c013a5dec00e23ed70a704302b'
COMMON_BODY_SHA='34f1c1785eea2783f3c2d8572a6e2e4ab6a7897ca1de89c0faac03f20b0a4253'
HISTORY_SHA='716461cd2558a6c37314006cb45cfda03ef1f554e69df2530e3f01e96bf84af2'


def digest(raw):return hashlib.sha256(raw).hexdigest()


def checked(name,sha):
    raw=(ROOT/'fixtures/original-complete-tree-source'/name).read_bytes();equal(digest(raw),sha);return json.loads(raw)


def expected(root,tree,public,supplied):
    old=checked('branch-static-body.reference.json',COMMON_BODY_SHA)
    presentations=checked('combined-branch-presentation.reference.json',PRESENTATION_SHA)
    history=checked('branch-history-all-app.reference.json',HISTORY_SHA)
    sealed={(s['project'],s['scenario']):s for s in presentations['scopes']}
    historic={(p,s['scenario']):s for p,r in history['projects'].items()for s in r['cases']}
    observed=capture(root,tree,public,read_prior(supplied),collect_pure_sections=True)
    scopes=[];total=members=known=known_members=rendered=held=0
    for project,source in observed['results'].items():
        for case in source['branch_witness']:
            key=(project,case['scenario']);fixed=sealed.pop(key);h=historic.pop(key)
            equal(fixed['observation_sha256'],h['observation_sha256'])
            comparisons=case.pop('source_pure_sections');rows=[]
            for i,(section,branch,fixed_row,history_row) in enumerate(zip(comparisons,case['branches'],fixed['rows'],h['rows'],strict=True)):
                presentation=fixed_row['presentation'];represented=fixed_row['ordinary_group_represented']
                equal(section['source_branch'],branch['name']);equal(section['source_branch'],presentation['source_branch'])
                equal(section['pr_title'],presentation['pr_title']);equal(section['pr_title'],history_row['pr_title'])
                equal(section['base_branch'],history_row['base_branch']);equal(section['member_count'],len(branch['members']))
                equal(section['members'],branch['members']);equal(section['members'],[m['identity']for m in presentation['members']])
                total+=1;members+=section['member_count'];known+=int(represented);known_members+=section['member_count']if represented else 0
                if section['status']=='observed_pure_sections_only':
                    equal(section['settings']['automerge'],branch['auto']);equal(section['settings']['recreate_closed'],history_row['recreate_closed'])
                    text=section['sections'];equal(sorted(text),['configuration','controls','extra_notes','footer','notes'])
                    require(all(isinstance(v,str) for v in text.values()));require('### Configuration' in text['configuration'])
                    require('<!-- rebase-check -->' in text['controls']);require('### Release Notes' not in ''.join(text.values()))
                    if case['scenario']=='common_currents':
                        common=old['projects'][project]['branches'][i];equal(section['source_branch'],common['source_branch']);equal(section['settings'],common['settings'])
                        # The previous static body remains untouched. Only its
                        # exact fixed policy settings are cross-checked here;
                        # no full body or warning call is part of this gate.
                    rendered+=int(represented)
                else:
                    equal(section['status'],'held_outside_fixed_pure_section_profile');require('sections' not in section);held+=int(represented)
                rows.append(dict(ordinary_group_represented=represented,observation=section))
            scopes.append(dict(project=project,commit=source['commit'],tree=source['tree'],scenario=case['scenario'],observation_sha256=fixed['observation_sha256'],rows=rows))
    equal(sealed,{});equal(historic,{});equal(observed,fixture('branch-witness.reference.json',SOURCE_SHA))
    equal((total,members,known,known_members),(79,168,69,155));equal(rendered+held,known)
    return dict(schema=1,revision=REVISION,tree_fixture_sha256=TREE_SHA,supplied_source_fixture_sha256=SUPPLIED_SOURCE_SHA,
                branch_witness_sha256=SOURCE_SHA,combined_presentation_sha256=PRESENTATION_SHA,common_static_body_sha256=COMMON_BODY_SHA,
                source_history_sha256=HISTORY_SHA,synthetic_release_catalog=True,scopes=scopes,ordinary_branches=known,ordinary_members=known_members,
                rendered_ordinary_branches=rendered,held_pure_section_ordinary_branches=held,held_source_branches=total-known,
                pure_sections_only=True,full_static_body_checked=False,warning_logic_called=False,dynamic_enrichment_checked=False,
                full_pr_body_checked=False,remote_stage=False)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root','tree-json','public-root','supplied-source-json'):p.add_argument('--'+name,type=Path,required=True)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--output',type=Path);mode.add_argument('--verify',type=Path)
    a=p.parse_args();result=expected(a.reference_root.resolve(),a.tree_json.resolve(),a.public_root.resolve(),a.supplied_source_json.resolve())
    raw=(json.dumps(result,ensure_ascii=False,indent=2,sort_keys=True)+'\n').encode()
    if a.verify:
        old=a.verify.read_bytes();require((gzip.decompress(old)if a.verify.suffix=='.gz'else old)==raw)
    else:
        with a.output.open('xb')as f:f.write(gzip.compress(raw,mtime=0)if a.output.suffix=='.gz'else raw)
    print(json.dumps(dict(sha256=digest(raw),source_cases=79,source_members=168,rendered_ordinary=result['rendered_ordinary_branches'],held_ordinary=result['held_pure_section_ordinary_branches'],held_source_branches=10,external_operations=0)))


if __name__=='__main__':main()
