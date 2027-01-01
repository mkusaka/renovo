"""Freeze only measured advanced ordinary metadata, never expected rendered bodies."""
import argparse
import copy
import hashlib
import json
from pathlib import Path
from best_practices_oracle import equal
from compare import require
from original_source_internal_checks_oracle import app_table

SOURCE_SHA='9ab4f5fe8c21832e6b284e09a7b64bcde5bda40beeb1d1d812882c3c24609957'


def freeze(raw):
    equal(hashlib.sha256(raw).hexdigest(),SOURCE_SHA);source=json.loads(raw)
    require(not source['source_branch_results_observed'] and not source['full_live_dashboard_complete'])
    points=[]
    for scope in app_table()['scopes']:
        project=scope['project']
        for case in source['projects'][project]['cases']:
            point,=[p for p in scope['scenarios']if p['scenario']==case['scenario']]
            equal(point['observation_sha256'],case['source_observation_sha256']);meta=case['metadata']
            equal([b['source_branch']for b in meta['branches']],point['source_roster_order'])
            cfg=copy.deepcopy(meta['config']);equal(cfg.pop('header'),cfg['header_raw']or'');equal(cfg.pop('footer'),cfg['footer_raw']or'')
            equal(cfg['osv_summary'],'none');require(not meta['source_branch_results_observed'] and not meta['security_section_executed'])
            points.append(dict(project=project,scenario=case['scenario'],local_base=scope['local_base'],source_observation_sha256=point['observation_sha256'],
                config=cfg,branches=meta['branches'],package_files=meta['package_files'],warning_section_present=bool(meta['dependency_warnings_markdown']),
                abandoned_section_present=bool(meta['abandoned_markdown'])))
    equal([len(p['branches'])for p in points],[16,16,20,20]);equal([sum(len(f['deps'])for f in p['package_files'])for p in points],[20,20,30,30])
    return dict(schema=1,actual_metadata_sha256=SOURCE_SHA,points=points)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--source',type=Path,required=True)
    mode=p.add_mutually_exclusive_group(required=True);mode.add_argument('--output',type=Path);mode.add_argument('--verify',type=Path)
    a=p.parse_args();raw=(json.dumps(freeze(a.source.read_bytes()),sort_keys=True,separators=(',',':'),ensure_ascii=False)+'\n').encode()
    if a.verify:require(a.verify.read_bytes()==raw)
    else:
        with a.output.open('xb')as f:f.write(raw)
    print(hashlib.sha256(raw).hexdigest())


if __name__=='__main__':main()
