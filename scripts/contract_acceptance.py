"""Actual independent v1 provider, plan serialization and contributor peer replay.

Uses only synthetic fixtures, the explicitly selected Renovo executable and
checked-in independent Python peers. No repository or runtime provider discovery.
"""
import argparse
import copy
import hashlib
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

from compare import load, require
from wire import check_provider, exchange, verify, verify_boundaries

ROOT = Path(__file__).resolve().parents[1]
DEPS = (
    {'current': '2.0.0', 'datasource': 'rubygems', 'file': 'api/Gemfile', 'manager': 'bundler', 'name': 'sample'},
    {'current': '1.0.0', 'datasource': 'npm', 'file': 'web/package.json', 'manager': 'npm', 'name': 'example'},
)
TARGETS = ('2.1.0', '1.1.0')
PATCH = {'api/Gemfile': "gem 'sample', '2.1.0'\n", 'web/package.json': '{"dependencies":{"example":"1.1.0"}}'}
NPM_SOURCE = '{\r\n  "label": "update 🚀",\r\n  "dependencies": {"alpha": "1.0.0", "beta": "1.0.0"}\r\n}\r\n'


def expected_plan():
    updates = [dict(dep=copy.deepcopy(dep), next=target) for dep, target in zip(DEPS, TARGETS, strict=True)]
    return dict(dependencies=2, groups=[dict(checked_files=sorted(PATCH), jobs=[dict(manager=u['dep']['manager'], updates=[u], workspace=u['dep']['file'].split('/')[0]) for u in updates], name='weekly')], schema=1, warnings=[])


def consume(raw):
    # Independent fixed consumer, not a general plan parser. Reject type
    # confusion and all changed identities, grouping or path evidence.
    value = load(raw)
    require(type(value['schema']) is int and type(value['dependencies']) is int)
    require(value == expected_plan())
    return [u for g in value['groups'] for j in g['jobs'] for u in j['updates']]


def command(binary, directory, args, data, ok=True):
    p = subprocess.run([str(binary), *args], cwd=directory, env={}, input=data, capture_output=True, timeout=30)
    if ok:
        require(p.returncode == 0 and not p.stderr)
    else:
        require(p.returncode == 1 and not p.stdout)
    return p.stdout


def frame(binary, directory, identifier, request):
    data = json.dumps(dict(min_schema=1, max_schema=1, id=identifier, request=request), ensure_ascii=False, separators=(',', ':')).encode()
    result = exchange(binary, directory, data)
    require(result.returncode == 0 and not result.stderr)
    r = load(result.stdout)
    require(r == dict(schema=1, id=identifier, result=r['result']))
    return r['result']


def peer(directory, name, source):
    path = Path(directory) / name
    path.write_bytes(source.read_bytes())
    path.chmod(0o500)
    return path


def audit_peer(binary, directory):
    source = ROOT / 'tests/support/provider.py'
    good = peer(directory, 'normal', source)
    drift = peer(directory, 'drift', source)
    npm = dict(files={'package.json': NPM_SOURCE}, config="{groupName:'local-only'}", releases={'npm:alpha':['1.1.0'], 'npm:beta':['1.2.0']})
    data = json.dumps(npm, ensure_ascii=False).encode()
    result = check_provider(binary, good, directory, data)
    require(result.returncode == 0 and not result.stderr)
    require(load(result.stdout) == dict(schema=1, manifests=1, dependencies=2, custom_dependencies=0, groups=1, edits=2))
    denied = check_provider(binary, drift, directory, data)
    require(denied.returncode == 1 and not denied.stdout and denied.stderr == b'renovo: provider comparison failed\n')
    requirements = peer(directory, 'requirements', ROOT / 'examples/provider_requirements.py')
    py = dict(config='{}', files={'requirements.txt': 'sample[cli] == 1.2.3 # keep\r\n'}, releases={'pypi:sample': ['1.2.4']})
    result = check_provider(binary, requirements, directory, json.dumps(py).encode())
    require(result.returncode == 0 and not result.stderr)
    require(load(result.stdout) == dict(schema=1, manifests=1, dependencies=1, custom_dependencies=0, groups=1, edits=1))
    page = {'op':'releases','datasource':'pypi','body':'{"releases":{"1.2.4":[{}],"1.2.3":[{}]}}'}
    expected = dict(Ok=dict(op='releases', versions=['1.2.3','1.2.4']))
    require(frame(binary, directory, 31, page) == expected)
    require(frame(requirements, directory, 31, page) == expected)


def run(binary):
    wire = verify(binary, strict=True)
    boundaries = verify_boundaries(binary, malformed_stderr=b'renovo: invalid provider request\n')
    require(wire == 18 and boundaries == 16)
    original = (ROOT / 'fixtures/mixed.json').read_bytes()
    snapshot = load(original)
    reversed_input = dict(reversed(tuple(snapshot.items())))
    reversed_input['files'] = dict(reversed(tuple(snapshot['files'].items())))
    reversed_input['releases'] = dict(reversed(tuple(snapshot['releases'].items())))
    with TemporaryDirectory(prefix='renovo-contract-acceptance-') as directory:
        baseline = command(binary, directory, ['plan'], original)
        updates = consume(baseline)
        for data in (original, json.dumps(snapshot, sort_keys=True).encode(), json.dumps(reversed_input).encode()):
            require(command(binary, directory, ['plan'], data) == baseline)
        evidence = load(command(binary, directory, ['plan-evidence'], original))
        for key, expected in (('complete', True), ('schedule_filtered', False), ('unusable_catalog', False)):
            require(evidence.pop(key) is expected)
        require(evidence == expected_plan())
        output = load(command(binary, directory, ['patch', 'weekly'], original))
        require(output == PATCH)
        for i, update in enumerate(updates):
            file = update['dep']['file']
            request = dict(op='edit', contents=snapshot['files'][file], update=update)
            require(frame(binary, directory, i, request) == dict(Ok=dict(op='edit', contents=PATCH[file])))
        # The independent consumer replays exactly the serialized identities;
        # the Rust protocol rejects wrong manager/datasource/name/current,
        # invalid next value and traversal, instead of constructing a patch.
        request = dict(op='edit', contents=snapshot['files'][DEPS[1]['file']], update=updates[1])
        negatives = [('current','0.0.0','rejected'),('name','other','rejected'),('datasource','pypi','rejected'),('manager','bundler','rejected'),('file','../package.json','invalid_path'),('next','not-a-version','rejected')]
        for i,(key,value,error) in enumerate(negatives):
            changed = copy.deepcopy(request)
            target = changed['update'] if key == 'next' else changed['update']['dep']
            target[key] = value
            require(frame(binary, directory, 10+i, changed) == dict(Err=error))
        replanned = dict(snapshot, files=PATCH)
        after = load(command(binary, directory, ['plan'], json.dumps(replanned).encode()))
        require(after == dict(dependencies=2, groups=[], schema=1, warnings=[]))
        audit_peer(binary, directory)
        invalid_config = dict(snapshot, config='{provider:"./not-approved"}')
        command(binary, directory, ['plan'], json.dumps(invalid_config).encode(), ok=False)
    return dict(schema=1, plan_sha256=hashlib.sha256(baseline).hexdigest(), repeat_plan_bytes=3, serialized_updates=2, exact_patch_files=2, empty_replan=1, provider_wire_exchanges=wire, provider_boundary_exchanges=boundaries, identity_and_version_rejections=len(negatives), independent_peers=2, drift_rejected=1, invalid_provider_config_rejected=1, external_registry=False, executable_authority=False)


if __name__ == '__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', required=True, type=Path)
    args=parser.parse_args()
    try:
        print(json.dumps(run(args.binary.resolve(strict=True)), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit('Independent provider/plan contract replay failed')
