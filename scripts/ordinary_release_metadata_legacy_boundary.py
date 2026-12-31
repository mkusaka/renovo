"""Read-only old-label-mode boundary, not native latest/deprecation support."""
import argparse
import json
from pathlib import Path
import subprocess
import sys

from best_practices_composite_oracle import PROFILES,ROOT,invoke,request_for
from compare import REVISION,load,require
from public_corpus import read_files
from ordinary_release_metadata_oracle import capture

CONTROLS=('latest_lower','deprecated_target_current_clean','unstable_target')


def observed_payload(profile,files,source,recommended,scenario,filtered):
    declarations=[];expected=set()
    for row in source['reports']:
        case=next(c for c in row['cases'] if c['scenario']==scenario)
        # This diagnostic deliberately stays in the old canonical-stable,
        # observed-current domain. Never synthesize a current release or
        # erase metadata uncertainty from an actual source request.
        require(case['lookup_current']==row['locked']);raw=case['after_datasource'];require(all('-' not in r['version'] for r in raw));require(any(r['version']==row['locked'] for r in raw))
        allowed={row['locked'],*case['source_filter']}
        releases=[dict(version=r['version'],published=r['published']) for r in raw if not filtered or r['version'] in allowed]
        declarations.append(dict(dep_type=row['dep_type'],dep_name=row['name'],current_version=row['locked'],source=dict(status='observed',url=row['source_url']),releases=releases))
        if row['strategy']=='bump' or row['declared']==row['locked']:
            expected.update((row['dep_type'],row['name'],u['release']) for u in case['lookup_updates'] if u['type'] in ('patch','minor','major'))
    basis_source=dict(rulesDigest=source['catalog_digest'],rulesText=source['raw_rules_text'])
    q=request_for(profile,files,basis_source,dict(declarations=declarations),recommended);q['scope']='ordinary_separate_buckets';return q,expected


def selected(report):
    require(not any(report[k] for k in ('full_config_supported','full_repository_plan','registry_availability_verified','artifact_complete','executable')))
    return {(row['key']['dep_type'],row['key']['dep_name'],c['key']['target']) for row in report['declarations'] for c in row['candidates'] if c['status']=='selected_in_finite_separate_buckets_scope'}


def boundary(root,public,binary,reference):
    inventory=load((ROOT/'fixtures/public-corpus.json').read_bytes());recommended=(root/'lib/data/monorepo.json').read_text();summary=[]
    for scenario in CONTROLS:
        source_count=filtered_count=unfiltered_count=differing=0
        for project,source in reference['results'].items():
            profile=PROFILES[project];files=read_files(public/project,inventory[project]['files'])
            raw,expected=observed_payload(profile,files,source,recommended,scenario,False);prefiltered,_=observed_payload(profile,files,source,recommended,scenario,True)
            a=invoke(binary,raw);b=invoke(binary,prefiltered);raw_picks=selected(a);prefiltered_picks=selected(b);require(prefiltered_picks==expected and raw_picks!=expected)
            require(not a['finite_scope_complete'] and not b['finite_scope_complete'])
            source_count+=len(expected);filtered_count+=len(prefiltered_picks);unfiltered_count+=len(raw_picks);differing+=len(raw_picks^expected)
        summary.append(dict(scenario=scenario,source_selected=source_count,old_prefiltered_selected=filtered_count,old_unfiltered_selected=unfiltered_count,old_unfiltered_symmetric_difference=differing))
    return dict(revision=REVISION,old_explicit_mode_only=True,source_metadata_native_supported=False,full_config_supported=False,rows=summary)


def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('public',type=Path);p.add_argument('--sources',type=Path,default=ROOT/'fixtures/best-practices-audit/public-npm-current-sources.reference.json');p.add_argument('--binary',type=Path,required=True);a=p.parse_args()
    try:print(json.dumps(boundary(a.root,a.public,a.binary.resolve(strict=True),capture(a.root,a.public,a.sources)),sort_keys=True))
    except (OSError,ValueError,TypeError,KeyError,subprocess.SubprocessError):sys.exit('old explicit finite-mode metadata boundary failed')

if __name__=='__main__':main()
