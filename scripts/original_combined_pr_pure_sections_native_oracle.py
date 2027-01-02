"""Compare native five pure fragments to independent fixed source evidence.

No body assembly, warning/enrichment/provider operation or actual authority.
A compact ordinary Cargo expectation is derived only from the source fixture.
"""
import argparse
import gzip
import hashlib
import json
from pathlib import Path
from best_practices_oracle import equal
from compare import require
from original_app_internal_checks_oracle import snapshot
from original_combined_ordinary_lifecycle_oracle import DATA,DATA_SHA,FLAGS,derive
from original_complete_tree_candidates_native_oracle import invoke
from original_source_auto_rebase_oracle import evaluate
from original_source_internal_checks_oracle import app_table,fixtures

ROOT=Path(__file__).resolve().parents[1]
SOURCE=ROOT/'fixtures/original-complete-tree-source/combined-pr-pure-sections.reference.json.gz'
SOURCE_SHA='c9cae58b255cb57350e839221098f3e911cba1604f41cb881f09dfa25f9b042e'
GZIP_SHA='3a58c72963907d8eff27e475bc99e056dcd088e000f12b1801651811cc48c3b3'


def digest(raw):return hashlib.sha256(raw).hexdigest()


def source_reference():
    raw=SOURCE.read_bytes();equal(digest(raw),GZIP_SHA);raw=gzip.decompress(raw);equal(digest(raw),SOURCE_SHA);return json.loads(raw)


def compact(reference):
    scopes=[]
    for scope in reference['scopes']:
        rows=[]
        for r in scope['rows']:
            o=r['observation'];known=r['ordinary_group_represented']
            h=digest(json.dumps(o,sort_keys=True,ensure_ascii=False,separators=(',',':')).encode())if known else None
            if known:equal(o['status'],'observed_pure_sections_only')
            rows.append(dict(source_branch=o['source_branch'],member_count=o['member_count'],ordinary_group_represented=known,observation_sha256=h))
        scopes.append(dict(project=scope['project'],scenario=scope['scenario'],observation_sha256=scope['observation_sha256'],rows=rows))
    return dict(schema=1,source_sha256=SOURCE_SHA,scopes=scopes)


def native(binary,original,app,cases,source):
    snapshots={(s['project'],s['scenario']):s for s in source['scopes']};counts=[0,0,0,0]
    for c in cases:
        project=c['project'];scope,=[s for s in app['scopes']if s['project']==project]
        point,=[p for p in scope['scenarios']if p['scenario']==c['scenario']];expected=snapshots.pop((project,c['scenario']))
        req=snapshot(original,scope,point,[dict(group=r['group'])for r in c['roster']]);req.pop('pr_creation_order')
        req['source_internal_checks'].update({'include_original_'+flag:True for flag in FLAGS})
        for flag in ('maintenance_facts','held_literal_facts','branch_presentation'):req['source_internal_checks']['include_original_'+flag]=True
        before=evaluate(binary,req)
        req['source_internal_checks']['include_original_pr_pure_sections']=True
        got=evaluate(binary,req);summary=got['source_internal_checks_summary'];view=summary.pop('source_pr_pure_sections')
        equal(got,before);equal(summary['unrepresented_source_branches'],c['unsupported'])
        equal(view['status'],'reviewed_ordinary_source_pure_sections');equal(view['source_observation_sha256'],expected['observation_sha256']);equal(view['ordinary_sections'],len(c['roster']))
        equal({k:v for k,v in view.items()if k not in ('status','source_observation_sha256','ordinary_sections','rows')},dict(pure_sections_only=True,full_static_body_checked=False,warning_logic_called=False,dynamic_enrichment_checked=False,full_pr_body_checked=False,remote_stage=False,executable=False))
        candidate=invoke(binary,req['source_internal_checks']['candidate_request'])
        for row,source_row,branch in zip(view['rows'],expected['rows'],candidate['branches'],strict=True):
            source_observation=source_row['observation'];equal(row['source_branch'],source_observation['source_branch']);equal(row['source_branch'],branch['name']);equal(row['member_count'],source_observation['member_count'])
            if source_row['ordinary_group_represented']:
                equal(row['status'],'observed_pure_sections_only');o=row['observation']
                equal(o.pop('occurrence_ordinals'),[candidate['flattened'][i]['occurrence_ordinal']for i in branch['member_indices']]);equal(o,source_observation)
                counts[0]+=1;counts[1]+=row['member_count']
            else:
                equal(row['status'],'held_unrepresented_source_pure_sections');require('observation'not in row);counts[2]+=1;counts[3]+=row['member_count']
    equal(snapshots,{});equal(counts,[69,155,10,13]);return dict(native_cases=6,ordinary_sections=69,ordinary_members=155,held_branches=10,held_members=13,external_operations=0,full_static_body_checked=False)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--reference-root',type=Path)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--binary',type=Path);mode.add_argument('--freeze-cargo',type=Path)
    a=p.parse_args();source=source_reference()
    if a.freeze_cargo:
        raw=(json.dumps(compact(source),ensure_ascii=False,sort_keys=True,indent=2)+'\n').encode()
        with a.freeze_cargo.open('xb')as f:f.write(raw)
        print(json.dumps(dict(compact_sha256=digest(raw),source_sha256=SOURCE_SHA,ordinary_sections=69)))
    else:
        require(a.reference_root is not None);original,_,previous=fixtures(a.reference_root);app=app_table();cases=derive(original,previous,app);raw=DATA.read_bytes();equal(digest(raw),DATA_SHA);equal(cases,json.loads(raw))
        print(json.dumps(native(a.binary,original,app,cases,source)))


if __name__=='__main__':main()
