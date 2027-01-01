"""Compare automatic ordinary typed priority against fixed source processing order."""
import argparse
import copy
import hashlib
import json
from pathlib import Path

from best_practices_oracle import equal, PI
from original_app_internal_checks_oracle import snapshot
from original_source_auto_rebase_oracle import evaluate
from original_source_internal_checks_oracle import app_table, fixtures

SOURCE_PRIORITY_SHA = "63448f75c7b5b2dbbd6a7fe6f4d573fd024c570682addd1a44c62355cafea8fd"


def native(binary, original, source):
    app = app_table()
    counts = dict(snapshots=0, ready=0, pending=0, quota_held=0, created=0, source_order_changed=0)
    for scope in app['scopes']:
        project = scope['project']
        cases = source['projects'][project]['cases']
        for point, case in zip(scope['scenarios'], cases, strict=True):
            equal(case['scenario'], point['scenario'])
            equal(case['observation_sha256'], point['observation_sha256'])
            groups = point['groups']
            order = case['represented_order']
            ready = case['represented_ready_order']
            for usage in (0, 1, 2):
                base = snapshot(original, scope, point, groups)
                base['created_last_hour'] = usage
                base['pr_creation_order'] = order
                explicit = evaluate(binary, base)
                automatic = copy.deepcopy(base)
                automatic.pop('pr_creation_order')
                got = evaluate(binary, automatic)
                equal(got.pop('source_priority'), dict(source_observation_sha256=point['observation_sha256'],
                    source_branch_count=point['source_branch_count'], ordered_desired_groups=order,
                    whole_repository_quota_verified=False))
                equal(got, explicit)
                expected_created = set(ready[:max(0, 2-usage)] if project == PI else ready)
                expected_pending = set(order) - set(ready)
                actual = {row['group']: row['action'] for row in got['decisions']}
                equal(sorted(actual), sorted(order))
                equal(sorted(name for name, action in actual.items() if action == 'create'), sorted(expected_created))
                equal(sorted(name for name, action in actual.items() if action == 'hold_checks'), sorted(expected_pending))
                equal(sorted(name for name, action in actual.items() if action == 'hold_quota'), sorted(set(ready)-expected_created))
                # The exact legacy source-less/explicit behavior is asserted by
                # the existing independent app lifecycle comparator and tests.
                counts['snapshots'] += 1; counts['ready'] += len(ready)
                counts['pending'] += len(expected_pending); counts['created'] += len(expected_created)
                counts['quota_held'] += len(ready)-len(expected_created)
            if project == PI and set(ready[:2]) != set(sorted(ready)[:2]):
                counts['source_order_changed'] += 1
    equal(counts['snapshots'], 18)
    return counts


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for option in ('reference-root', 'priority-reference', 'binary'):
        p.add_argument('--' + option, type=Path, required=True)
    a = p.parse_args()
    original, _, _ = fixtures(a.reference_root)
    raw = a.priority_reference.read_bytes()
    equal(hashlib.sha256(raw).hexdigest(), SOURCE_PRIORITY_SHA)
    source = json.loads(raw)
    print(json.dumps(dict(native=native(a.binary.resolve(), original, source), external_operations=0), indent=2))


if __name__ == '__main__':
    main()
