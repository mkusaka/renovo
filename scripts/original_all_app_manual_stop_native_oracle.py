"""Ordinary read-only lifecycle manual/stop comparison on all exact app Groups."""
import argparse
import json
from pathlib import Path

from best_practices_oracle import equal
from freeze_original_all_app_manual_stop import freeze
from original_all_app_manual_stop_source_oracle import HISTORY_SHA
from original_app_internal_checks_oracle import snapshot
from original_complete_tree_candidates_native_oracle import fixture
from original_source_auto_rebase_oracle import evaluate, HEADS
from original_source_internal_checks_oracle import app_table, fixtures


def source_snapshot(original, scope, point, history, rows, variant, groups=None):
    groups = point['groups'] if groups is None else groups
    actual = snapshot(original, scope, point, groups)
    actual['policy']['sourceAutoRebase'] = True
    actual['source_group_merge_intents'] = True
    actual['checks'] = []
    by_history={r['source_branch']:r for r in history['rows']};by_label={r['source_branch']:r for r in rows['rows']}
    head=HEADS[scope['project']];base=scope['local_base']
    actual['open'] = []
    expected={}
    for i,g in enumerate(groups):
        group=g['group'];name=group['name'];number=21+i
        row=by_history[name]; labels=by_label[name]
        equal([labels['rebase_label'],labels['stop_updating_label']],['rebase','stop-updating'])
        actual['open'].append(dict(number=number,group=group,head=head,bot_owned=True,manually_edited=False))
        obs=dict(number=number,head=head,base=base,source_observation_sha256=point['observation_sha256'],
            source_presentation_sha256=history['presentation_sha256'],target_branch=row['base_branch'],complete=True,
            title=row['pr_title'],labels=[],rebase_checkbox=False,branch_exists=True,pr_open=True,
            target_branch_unchanged=True,internal_checks_satisfied=True,schedule_allows_update=True,
            commit_quota_available=True,dashboard_request_absent=True)
        check=dict(number=number,head=head,base=base,behind=False,required_checks_passed=True,mergeable=True,
            reviews_satisfied=True,draft=False,source_auto_rebase=dict(source_mode='auto',keep_updated=False,
                merge_queue=False,force_up_to_date=False,conflicted=False,branch_modified=False))
        if variant=='manual':
            signal=('title','label','checkbox')[i%3]
            if signal=='title':obs['title']='rebase! '+obs['title']
            if signal=='label':obs['labels']=[labels['rebase_label']]
            if signal=='checkbox':obs['rebase_checkbox']=True
            check['source_manual_rebase']=obs
            expected[name]=dict(action='hold_checks' if g['pending'] else 'rebase',
                manual=None if g['pending'] else dict(status='ready',signal=signal,source_user_rebase_requested=True,label_removed=False,executable=False),stop=None)
        elif variant=='none':
            check['source_manual_rebase']=obs
            expected[name]=dict(action='hold_checks' if g['pending']else 'unchanged',manual=None if g['pending'] else dict(status='no_request',signal='none',source_user_rebase_requested=False,label_removed=False,executable=False),stop=None)
        elif variant=='stop_none':
            check['source_stop_updating']={k:obs[k]for k in ('number','head','base','source_observation_sha256','source_presentation_sha256','target_branch','complete','labels','branch_exists','rebase_checkbox','dashboard_request_absent')}
            expected[name]=dict(action='hold_checks' if g['pending']else 'unchanged',manual=None,
                stop=dict(status='not_set',source_stop_requested=False,label_operation=False,executable=False))
        elif variant in ('stop','stale'):
            obs['labels']=[labels['stop_updating_label']]
            if variant=='stale' or i%2==0:
                check['source_stop_updating']={k:obs[k]for k in ('number','head','base','source_observation_sha256','source_presentation_sha256','target_branch','complete','labels','branch_exists','rebase_checkbox','dashboard_request_absent')}
            else:
                obs['labels'].insert(0,labels['rebase_label']);check['source_manual_rebase']=obs
            stale=variant=='stale'
            expected[name]=dict(action='hold_checks' if stale else 'unchanged',manual=None,stop=dict(
                status='scope_unavailable' if stale else 'stop_updating',source_stop_requested=None if stale else True,label_operation=False,executable=False))
        else:raise ValueError('unknown fixed ordinary case')
        actual['checks'].append(check)
    return actual,expected


def compare(binary, req, expected):
    got=evaluate(binary,req);equal(got['dashboard_update'],None)
    counts=dict(manual_ready=0,pending_hold=0,manual_no_request=0,stop_held=0,stop_absent=0,stale_held=0)
    for item in got['decisions']:
        name=item['group'];expect=expected[name];equal(item['action'],expect['action'])
        equal(item.get('source_manual_rebase'),expect['manual']);equal(item.get('source_stop_updating'),expect['stop'])
        if expect['manual'] is not None:counts['manual_ready' if expect['manual']['status']=='ready' else 'manual_no_request']+=1
        if expect['stop'] is not None:
            key={'not_set':'stop_absent','stop_updating':'stop_held','scope_unavailable':'stale_held'}[expect['stop']['status']];counts[key]+=1
        if expect['action']=='hold_checks' and (expect['stop'] is None or expect['stop']['status']=='not_set'):
            counts['pending_hold']+=1
    equal(len(got['decisions']),len(expected));return counts


def native(binary, original, source):
    history=fixture('branch-history-all-app.reference.json',HISTORY_SHA)
    app=app_table();counts=dict(snapshots=0,manual_ready=0,pending_hold=0,manual_no_request=0,stop_held=0,stop_absent=0,stale_held=0)
    for scope in app['scopes']:
        project=scope['project']
        for point,history_case,labels_case in zip(scope['scenarios'],history['projects'][project]['cases'],source['projects'][project]['cases'],strict=True):
            equal(point['observation_sha256'],labels_case['source_observation_sha256'])
            for variant in ('manual','none','stop_none','stop'):
                req,expected=source_snapshot(original,scope,point,history_case,labels_case,variant)
                for key,value in compare(binary,req,expected).items():counts[key]+=value
                counts['snapshots']+=1
            if point['scenario']=='mixed_age':
                transitions=[t for t in app['membership_transitions']if t['project']==project]
                stale=[dict(group=t['previous'])for t in transitions]
                req,expected=source_snapshot(original,scope,point,history_case,labels_case,'stale',stale)
                for key,value in compare(binary,req,expected).items():counts[key]+=value
    equal(counts,dict(snapshots=24,manual_ready=31,pending_hold=21,manual_no_request=31,stop_held=38,stop_absent=38,stale_held=3))
    return counts


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for name in ('reference-root','source-reference','binary'):p.add_argument('--'+name,type=Path,required=True)
    a=p.parse_args();original,_,_=fixtures(a.reference_root)
    raw=a.source_reference.read_bytes();freeze(raw)
    print(json.dumps(dict(native=native(a.binary.resolve(),original,json.loads(raw)),external_operations=0),indent=2))


if __name__=='__main__':main()
