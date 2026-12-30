"""Audit pinned mise, pre-commit, GitLab CI, GitHub Actions, npm, Bun runtime, Go, Bundler, NuGet, pip, PEP 621, Dockerfile and Cargo managers as a disposable v1 peer. Synthetic data only."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from compare import load, require
import edit_oracle
from groups_oracle import verify
from wire import exchange as wire_exchange, verify as verify_wire, verify_boundaries


# Run before loading Node or upstream modules. The Python decoder rejects
# duplicate fields and retains the full unsigned correlation ID. Keep the
# normalized frame on stdin, never in the process arguments or environment.
ADMISSION = r"""
import json, math

def check(ok):
    if not ok:
        raise ValueError

def unsigned(token):
    # int("-0") loses its sign. The Rust u64 and u16 decoders reject it.
    check(not token.startswith("-") and len(token) <= 20)
    return int(token)

def unique(pairs):
    fields = dict(pairs)
    check(len(fields) == len(pairs))
    return fields

def strings(value, keys):
    check(type(value) is dict and set(value) == set(keys))
    check(all(type(field) is str for field in value.values()))

def validate_page(value, depth=0):
    if type(value) is dict:
        check(depth < 127)
        for key, child in value.items():
            key.encode()
            validate_page(child, depth + 1)
    elif type(value) is list:
        check(depth < 127)
        for child in value:
            validate_page(child, depth + 1)
    elif type(value) is str:
        value.encode()
    elif type(value) is float:
        check(math.isfinite(value))

def docker_names(page):
    check(type(page) is dict)
    shape = set(page) & {'tags', 'results', 'has_additional'}
    if shape == {'tags'}:
        if page['tags'] is not None:
            check(type(page['tags']) is list)
            yield from page['tags']
        return
    if shape == {'tags', 'has_additional'}:
        check(type(page['has_additional']) is bool)
        rows = page['tags']
    else:
        check(shape == {'results'})
        rows = page['results']
    check(type(rows) is list)
    for row in rows:
        yield row['name']

def go_names(body):
    import re
    pattern = re.compile(r'v([0-9]{1,20})\.([0-9]{1,20})\.([0-9]{1,20})(?:-([0-9A-Za-z.-]+))?(?:\+([0-9A-Za-z.-]+))?')
    # Match str::lines. Only strip CR as part of CRLF. Bound each scan
    # before slicing so neither a long row nor a page of blank lines
    # needs a second page-sized allocation.
    start = 0
    while start < len(body):
        end = body.find('\n', start, start + 514)
        if end == -1:
            check(len(body) - start <= 512)
            line = body[start:]
            start = len(body)
        else:
            line = body[start:end].removesuffix('\r')
            check(len(line) <= 512)
            start = end + 1
        match = pattern.fullmatch(line)
        check(match)
        for part in match.group(1, 2, 3):
            check((part == '0' or not part.startswith('0')) and int(part) < 1 << 64)
        for index in (4, 5):
            if match[index] is not None:
                for token in match[index].split('.'):
                    check(token)
                    if index == 4 and token.isdigit():
                        check(token == '0' or not token.startswith('0'))
        yield line

def release_names(source, page):
    if source == 'npm':
        versions = page['versions']
        check(type(versions) is dict)
        for name, row in versions.items():
            check(type(row) is dict and row.get('version', name) == name)
            yield name
    elif source == 'docker':
        yield from docker_names(page)
    elif source == 'nuget':
        check(type(page['versions']) is list)
        yield from page['versions']
    elif source == 'pypi':
        releases = page['releases']
        check(type(releases) is dict)
        for name, artifacts in releases.items():
            check(type(artifacts) is list)
            available = False
            for artifact in artifacts:
                check(type(artifact) is dict)
                yanked = artifact.get('yanked', False)
                check(type(yanked) is bool)
                # An available file must not hide a malformed later file.
                available |= not yanked
            if available:
                yield name
    else:
        check(source in ('crate', 'rubygems'))
        rows = page['versions'] if source == 'crate' else page
        check(type(rows) is list)
        for row in rows:
            check(type(row) is dict)
            name = row['num' if source == 'crate' else 'number']
            yanked = row['yanked'] if source == 'crate' else row.get('yanked', False)
            check(type(name) is str and type(yanked) is bool)
            if not yanked:
                yield name

def inventory(request, identifier, limit):
    # Local inventory only. No upstream HTTP datasource or manager.
    check(allow_metadata)
    if request['datasource'] == 'go':
        names = go_names(request['body'])
    else:
        page = json.loads(request['body'], object_pairs_hook=unique, parse_int=float)
        validate_page(page)
        names = release_names(request['datasource'], page)
    versions = set()
    for name in names:
        check(type(name) is str and len(name.encode()) <= 512 and name.strip())
        check(not any(ord(c) < 32 or 127 <= ord(c) <= 159 for c in name))
        versions.add(name)
    result = dict(Ok=dict(op='releases', versions=sorted(versions)))
    data = json.dumps(dict(schema=1, id=identifier, result=result),
                      ensure_ascii=False, separators=(',', ':')).encode()
    check(len(data) <= limit)
    return data

def admit():
    limit = 16 << 20
    raw = sys.stdin.buffer.read(limit + 1)
    check(0 < len(raw) <= limit)
    data = json.loads(raw.decode('utf8'), object_pairs_hook=unique, parse_int=unsigned)
    check(type(data) is dict and set(data) == {'id', 'min_schema', 'max_schema', 'request'})
    for key, bits in (('id', 64), ('min_schema', 16), ('max_schema', 16)):
        check(type(data[key]) is int and 0 <= data[key] < 1 << bits)
    request = data['request']
    check(type(request) is dict)
    op = request['op']
    path = None
    if op == 'edit':
        check(set(request) == {'op', 'contents', 'update'} and type(request['contents']) is str)
        update = request['update']
        check(type(update) is dict and set(update) == {'dep', 'next'} and type(update['next']) is str)
        strings(update['dep'], ('file', 'manager', 'datasource', 'name', 'current'))
        path = update['dep']['file']
    else:
        strings(request, {'describe': ('op',), 'extract': ('op','file','contents'),
                          'releases': ('op','datasource','body')}[op])
        path = request.get('file')
    # Validate all strings as UTF-8 even if the requested range is unsupported.
    # Metadata and negotiation need no second serialized frame.
    if op == 'releases':
        request['body'].encode()
        request['datasource'].encode()
    elif op != 'describe':
        data['id'] = str(data['id'])
        encoded = json.dumps(data, ensure_ascii=False, separators=(',', ':')).encode()
    error = None
    if not data['min_schema'] <= 1 <= data['max_schema']:
        error = 'unsupported_schema'
    elif op == 'describe':
        metadata = dict(op=op, operations=['describe', 'extract', 'edit', 'releases'], max_bytes=limit)
        print(json.dumps(dict(schema=1, id=data['id'], result=dict(Ok=metadata))))
        sys.exit(0)
    elif path is not None and (any(c in '\\:' or ord(c) < 32 or 127 <= ord(c) <= 159 for c in path)
            or any(p in ('', '.', '..') or p.rstrip('. ').lower() == '.git' for p in path.split('/'))):
        error = 'invalid_path'
    elif path == 'bun.lock':
        # The single-file wire does not model lock declarations. Only
        # acknowledge bytes approved independently by the comparison runner.
        import hashlib
        if op == 'extract' and hashlib.sha256(request['contents'].encode()).hexdigest() in bun_locks:
            result = dict(Ok=dict(op=op, dependencies=[]))
            print(json.dumps(dict(schema=1, id=int(data['id']), result=result)))
            sys.exit(0)
        error = 'rejected'
    elif op == 'edit':
        # The two writable fixture profiles require the matching identity
        # before Node receives any filesystem permission.
        writers = {'Cargo.toml': ('cargo', 'crate'), 'requirements.txt': ('pip_requirements', 'pypi')}
        dep = request['update']['dep']
        if path in writers and writers[path] != (dep['manager'], dep['datasource']):
            error = 'rejected'
    elif op == 'releases':
        try:
            response = inventory(request, int(data['id']), limit)
        except (ValueError, TypeError, KeyError, RecursionError):
            error = 'rejected'
        else:
            sys.stdout.buffer.write(response)
            sys.exit(0)
    if error:
        print(json.dumps(dict(schema=1, id=int(data['id']), result=dict(Err=error))))
        sys.exit(0)
    with os.fdopen(os.memfd_create('provider-request'), 'wb') as frame:
        frame.write(encoded)
        frame.seek(0)
        os.dup2(frame.fileno(), 0)
    return op, path

try:
    operation, manifest = admit()
except (ValueError, TypeError, KeyError, RecursionError, OSError):
    sys.exit(1)
"""


PROBE = r"""
import {readFileSync, writeFileSync} from 'node:fs';
const limit=16<<20;
const frame=readFileSync(0);
if(frame.length>limit+2)process.exit(1);
const {id,min_schema,max_schema,request}=JSON.parse(frame);
if(typeof id!=='string'||min_schema>1||max_schema<1)process.exit(1);
const {op}=request;
function check(ok){if(!ok)throw Error('rejected')}
async function respond(){
  if(pipPolicy){
    check(op==='extract'||op==='edit');
    check(request.contents.startsWith('# local-tool=7.0.0\n') && !frame.includes('7.0.1'));
  }
  check(op==='extract'||op==='edit');
  const file=op==='extract'?request.file:request.update.dep.file;
  const npmPin=/^([~^]?)((?:0|[1-9]\d{0,14})(?:\.(?:0|[1-9]\d{0,14})){2})$/;
  let npmValue;
  if(file==='package.json' && op==='edit'){
    // This bridge only edits literal three-part pins and the simple
    // caret/tilde forms. A target may repeat or omit the current operator.
    const {dep,next}=request.update;
    const from=npmPin.exec(dep.current), to=npmPin.exec(next);
    check(from && to && (!to[1] || to[1]===from[1]));
    npmValue=from[1]+to[2];
  }
  // A manager's first trace otherwise emits an uninitialized-logger
  // warning on stderr, even when LOG_LEVEL is fatal. Keep wire checks strict.
  const {init}=await import('./lib/logger/index.ts');
  await init();
  if(file==='.bun-version'){
    const version=/^(?:0|[1-9]\d{0,5})(?:\.(?:0|[1-9]\d{0,5})){2}$/;
    const current=request.contents.trimEnd();
    const suffix=request.contents.slice(current.length);
    check(version.test(current) && ['','\n','\r\n'].includes(suffix));
    const {extractPackageFile}=await import('./lib/modules/manager/bun-version/index.ts');
    const {api}=await import('./lib/modules/versioning/npm/index.ts');
    function confirm(source,expected){
      const {deps}=extractPackageFile(source);
      const d=deps[0];
      check(deps.length===1 && d.depName==='Bun' && d.packageName==='bun' && d.datasource==='npm'
        && !d.skipReason && d.currentValue===expected);
      return {file,name:d.packageName,current:expected,datasource:d.datasource,manager:'bun-version'};
    }
    const pin=confirm(request.contents,current);
    if(op==='extract')return {op,dependencies:[pin]};
    const {dep,next}=request.update;
    check(Object.entries(pin).every(([k,v])=>dep[k]===v) && version.test(next) && next!==current);
    const target=api.getNewValue({currentValue:current,currentVersion:current,newVersion:next,rangeStrategy:'bump'});
    check(target===next);
    const contents=target+suffix;
    confirm(contents,next);
    return {op,contents};
  }
  if(/^\.github\/workflows\/[a-z][a-z0-9-]{0,47}\.ya?ml$/.test(file)){
    // A fixed block layout cannot reinterpret shell text or expressions
    // as action references. Only full release tags are admitted.
    check(request.contents.length<=2048);
    const lines=request.contents.split('\n');
    check(lines.length===11 && /^name: [a-zA-Z0-9 -]{1,64}$/.test(lines[0])
      && lines[1]==='on: push' && lines[2]==='jobs:' && lines[3]==='  build:'
      && lines[4]==='    runs-on: self-hosted' && lines[5]==='    steps:'
      && lines[8]==='  reuse:' && lines[10]==='');
    const tag=/^v(?:0|[1-9]\d{0,5})(?:\.(?:0|[1-9]\d{0,5})){2}$/;
    const rows=[6,7,9].map((index,i)=>{
      const prefix=i===2?'    uses: ':'      - uses: ';
      check(lines[index].startsWith(prefix));
      const raw=lines[index].slice(prefix.length);
      const m=/^(["']?)([a-z][a-z0-9-]{0,38}\/[a-z][a-z0-9-]{0,63})(\/\.github\/workflows\/[a-z][a-z0-9-]{0,47}\.ya?ml)?@(v[\d.]+)\1$/.exec(raw);
      check(m && Boolean(m[3])===(i===2) && tag.test(m[4]));
      return {index,prefix,role:i===2?'workflow':'action',
              pin:{file,name:m[2],current:m[4],manager:'github-actions',datasource:'github-tags'}};
    });
    check(new Set(rows.map(row=>row.pin.name)).size===rows.length);
    // This single-manifest profile supplies no actions.lock. Seed the
    // manager's missing-lock observation without a filesystem lookup.
    const memory=await import('./lib/util/cache/memory/index.ts');
    const {buildCacheKey}=await import('./lib/util/cache/package/key.ts');
    const {actionsLockFile}=await import('./lib/modules/manager/github-actions/common.ts');
    memory.init();
    memory.set(buildCacheKey('github-actions',actionsLockFile),Promise.resolve({type:'missing'}));
    const {extractPackageFile}=await import('./lib/modules/manager/github-actions/extract.ts');
    async function confirm(source){
      const {deps}=await extractPackageFile(source,file,{});
      check(deps.length===rows.length);
      for(const [i,{index,prefix,role,pin}] of rows.entries()){
        const d=deps[i];
        check(d.depName===pin.name && (d.packageName??d.depName)===pin.name && d.depType===role
          && d.datasource===pin.datasource && d.currentValue===pin.current && d.versioning==='github-actions'
          && !d.skipReason && !d.currentDigest && !d.currentDigestShort && !d.digestManagedExternally
          && d.replaceString===lines[index].slice(prefix.length));
      }
      return deps;
    }
    const deps=await confirm(request.contents);
    if(op==='extract')return {op,dependencies:rows.map(row=>row.pin)};
    const {dep,next}=request.update;
    const pos=rows.findIndex(({pin})=>Object.entries(pin).every(([k,v])=>dep[k]===v));
    check(pos>=0 && tag.test(next) && next!==dep.current);
    const {api}=await import('./lib/modules/versioning/github-actions/index.ts');
    const target=api.getNewValue({currentValue:dep.current,currentVersion:dep.current,
                                  newVersion:next,rangeStrategy:'replace'});
    check(target===next);
    const {compile}=await import('./lib/util/template/index.ts');
    const replacement=compile(deps[pos].autoReplaceStringTemplate,{depName:dep.name,newValue:target});
    check(replacement===deps[pos].replaceString.replace('@'+dep.current,'@'+target));
    const {index,prefix,pin}=rows[pos];
    lines[index]=prefix+replacement;
    pin.current=target;
    const contents=lines.join('\n');
    await confirm(contents);
    return {op,contents};
  }
  if(file==='.gitlab-ci.yml' || file==='ci/.gitlab-ci.yaml'){
    check(request.contents.length<=1024);
    const lines=request.contents.split('\n');
    check(lines.length===5 && lines[0]==='include:' && lines[4]==='');
    const project=/^  (- )?project: ([a-z][a-z0-9_-]{0,62}(?:\/[a-z][a-z0-9_-]{0,62}){1,7})$/.exec(lines[1]);
    check(project);
    const indent=project[1]?'    ':'  ';
    check(lines[2].startsWith(indent) && lines[3].startsWith(indent));
    const match=/^ref: "(v[\d.]+)"(?: # [a-zA-Z0-9 .-]{1,64})?$/.exec(lines[2].slice(indent.length));
    const version=/^v(?:0|[1-9]\d{0,5})(?:\.(?:0|[1-9]\d{0,5})){2}$/;
    check(match && version.test(match[1]) && /^file: \/[a-z][a-z0-9-]{0,47}\.ya?ml$/.test(lines[3].slice(indent.length)));
    const pin={file,name:project[2],current:match[1],manager:'gitlabci-include',datasource:'gitlab-tags'};
    const {extractPackageFile}=await import('./lib/modules/manager/gitlabci-include/extract.ts');
    function confirm(source,expected){
      const {deps}=extractPackageFile(source,file);
      const d=deps[0];
      check(deps.length===1 && d.depType==='repository' && d.datasource===pin.datasource
        && d.depName===pin.name && d.currentValue===expected && !d.currentDigest && !d.skipReason
        && !d.registryUrls && d.replaceString==='ref: "'+expected+'"');
      return d;
    }
    const before=confirm(request.contents,pin.current);
    if(op==='extract')return {op,dependencies:[pin]};
    const {dep,next}=request.update;
    check(Object.entries(pin).every(([k,v])=>dep[k]===v) && version.test(next) && next!==pin.current);
    const {compile}=await import('./lib/util/template/index.ts');
    const replacement=compile(before.autoReplaceStringTemplate,{depName:pin.name,newValue:next});
    check(replacement==='ref: "'+next+'"');
    lines[2]=lines[2].replace(before.replaceString,replacement);
    const contents=lines.join('\n');
    confirm(contents,next);
    return {op,contents};
  }
  if(file==='.mise.toml' || file==='app/mise.toml'){
    check(request.contents.length<=512);
    const lines=request.contents.split('\n');
    check(lines.length===3 && lines[0]==='[tools]' && lines[2]==='');
    const version=/^(?:0|[1-9]\d{0,5})(?:\.(?:0|[1-9]\d{0,5})){2}$/;
    const entry=/^node = (\[ )?(\{ version = )?"([\d.]+)"( \})?( \])?(?: # [a-zA-Z0-9 .-]{1,64})?$/.exec(lines[1]);
    check(entry && version.test(entry[3]) && (entry[1]||entry[2])
      && !!entry[1]===!!entry[5] && !!entry[2]===!!entry[4]);
    const pin={file,name:'node',current:entry[3],manager:'mise',datasource:'node-version'};
    const {existsSync}=await import('node:fs');
    const localDir=process.cwd()+'/.renovo-mise-empty';
    check(!existsSync(localDir));
    const {GlobalConfig}=await import('./lib/config/global.ts');
    GlobalConfig.set({localDir});
    const {extractPackageFile}=await import('./lib/modules/manager/mise/extract.ts');
    async function confirm(source,expected){
      const {deps,lockFiles}=await extractPackageFile(source,file);
      const d=deps[0];
      check(!lockFiles && deps.length===1 && d.depType==='tools' && d.datasource===pin.datasource
        && d.depName===pin.name && d.packageName===pin.name && d.currentValue===expected
        && !d.lockedVersion && !d.skipReason && !d.registryUrls);
    }
    await confirm(request.contents,pin.current);
    if(op==='extract')return {op,dependencies:[pin]};
    const {dep,next}=request.update;
    check(Object.entries(pin).every(([k,v])=>dep[k]===v) && version.test(next) && next!==pin.current);
    lines[1]=lines[1].replace('"'+dep.current+'"','"'+next+'"');
    const contents=lines.join('\n');
    await confirm(contents,next);
    return {op,contents};
  }
  if(file==='.pre-commit-config.yaml'){
    check(request.contents.length<=2048);
    const lines=request.contents.split('\n');
    check(lines.length===10 && lines[0]==='repos:' && lines[9]==='');
    const version=/^v(?:0|[1-9]\d{0,5})(?:\.(?:0|[1-9]\d{0,5})){2}$/;
    const rows=[1,5].map(index=>{
      const repo=/^  - repo: https:\/\/(github|gitlab)\.com\/([a-z][a-z0-9_-]{0,62}(?:\/[a-z][a-z0-9_-]{0,62}){1,7})\.git$/.exec(lines[index]);
      const rev=/^    rev: '(v[\d.]+)'(?: # [a-zA-Z0-9 .-]{1,64})?$/.exec(lines[index+1]);
      check(repo && (repo[1]==='gitlab'||repo[2].split('/').length===2) && rev && version.test(rev[1])
        && lines[index+2]==='    hooks:' && /^      - id: [a-z][a-z0-9-]{0,47}$/.test(lines[index+3]));
      return {index,pin:{file,name:repo[2],current:rev[1],manager:'pre-commit',datasource:repo[1]+'-tags'}};
    });
    check(rows[0].pin.datasource!==rows[1].pin.datasource);
    const {extractPackageFile}=await import('./lib/modules/manager/pre-commit/extract.ts');
    function confirm(source){
      const {deps}=extractPackageFile(source,file);
      check(deps.length===rows.length);
      for(const [i,{pin}] of rows.entries()){
        const d=deps[i];
        check(d.depType==='repository' && d.datasource===pin.datasource && d.depName===pin.name
          && d.packageName===pin.name && d.currentValue===pin.current && !d.currentDigest
          && !d.skipReason && !d.registryUrls);
      }
    }
    confirm(request.contents);
    if(op==='extract')return {op,dependencies:rows.map(row=>row.pin)};
    const {dep,next}=request.update;
    const row=rows.find(({pin})=>Object.entries(pin).every(([k,v])=>dep[k]===v));
    check(row && version.test(next) && next!==dep.current);
    lines[row.index+1]=lines[row.index+1].replace("'"+dep.current+"'","'"+next+"'");
    row.pin.current=next;
    const contents=lines.join('\n');
    confirm(contents);
    return {op,contents};
  }
  if(file==='Dockerfile'){
    // Fixed multistage grammar. Never expand arguments or run the build.
    const lines=request.contents.split('\n');
    const syntax=/^# syntax=docker\/dockerfile:(\d{1,6}\.\d{1,6}\.\d{1,6})$/.exec(lines[0]);
    const offset=syntax?1:0;
    const external=!syntax && lines.length===6;
    check((external || lines.length===offset+4) && lines[offset+2]==='COPY --from=build /output /target'
      && lines.at(-1)==='');
    const pins=lines.slice(offset,offset+2).map((line,i)=>{
      const prefix=external?['FROM --platform=$BUILDPLATFORM ','FROM --platform=linux/amd64 '][i]:'FROM ';
      check(line.startsWith(prefix));
      const m=/^([a-z][a-z0-9-]{0,30}\/[a-z][a-z0-9-]{0,30}):(\d{1,6}\.\d{1,6}\.\d{1,6})( AS build)?$/.exec(line.slice(prefix.length));
      check(m && Boolean(m[3])===(i===0));
      return {file,name:m[1],current:m[2],datasource:'docker',manager:'dockerfile'};
    });
    const roles=['stage','final'];
    const positions=[0,1];
    if(syntax){
      pins.unshift({file,name:'docker/dockerfile',current:syntax[1],datasource:'docker',manager:'dockerfile'});
      roles.unshift('syntax');
      positions.push(2);
    }else if(external){
      const copy=/^COPY --from=(registry\.example\.org:5000\/team\/tool):(\d{1,6}\.\d{1,6}\.\d{1,6}) \/1\.2\.3 \/bin\/tool$/.exec(lines[3]);
      const mount=/^RUN --mount=type=bind,from=(example\/check):(\d{1,6}\.\d{1,6}\.\d{1,6}),target=\/tools echo 1\.2\.3$/.exec(lines[4]);
      check(copy && mount);
      for(const row of [copy,mount])
        pins.push({file,name:row[1],current:row[2],datasource:'docker',manager:'dockerfile'});
      // The last external image, even a mount, has the final role.
      // The COPY using the local stage alias adds no registry dependency.
      roles[1]='stage';
      roles.push('stage','final');
      positions.push(3,4);
    }
    check(new Set(pins.map(row=>row.name)).size===pins.length);
    const {extractPackageFile}=await import('./lib/modules/manager/dockerfile/extract.ts');
    function confirm(source){
      const {deps}=extractPackageFile(source,file,{});
      check(deps.length===pins.length);
      for(const [i,pin] of pins.entries()){
        const d=deps[i];
        check(d.depName===pin.name && d.packageName===pin.name && d.datasource===pin.datasource
          && d.depType===roles[i] && d.currentValue===pin.current
          && d.replaceString===pin.name+':'+pin.current && !d.skipReason && !d.currentDigest);
      }
      return deps;
    }
    const deps=confirm(request.contents);
    if(op==='extract')return {op,dependencies:pins};
    const {dep,next}=request.update;
    const pos=pins.findIndex(row=>Object.entries(row).every(([k,v])=>dep[k]===v));
    check(pos>=0 && /^\d{1,6}\.\d{1,6}\.\d{1,6}$/.test(next) && next!==dep.current);
    const {compile}=await import('./lib/util/template/index.ts');
    const image=compile(deps[pos].autoReplaceStringTemplate,{depName:dep.name,newValue:next});
    check(image===dep.name+':'+next);
    const line=positions[pos];
    lines[line]=lines[line].replace(deps[pos].replaceString,image);
    pins[pos].current=next;
    const contents=lines.join('\n');
    confirm(contents);
    return {op,contents};
  }
  if(file==='Gemfile'||file==='apps/api/Gemfile'||file==='apps/web/Gemfile'){
    // The pinned extractor preserves quotes. Accept only one literal pin
    // per line, without a Ruby runtime, filesystem resolver or lock file.
    check(request.contents.length<=65536 && !/\r(?!\n)|[\u2028\u2029]/.test(request.contents));
    const lines=request.contents.split('\n');
    if(lines.at(-1)==='')lines.pop();
    check(lines.length>0 && lines.length<=64);
    // Match the native receipt profile's sole origin, without resolving
    // it. Never pass a repository path to the upstream extractor.
    const origin='https://rubygems.org';
    const first=lines[0].replace(/\r$/,'');
    const explicit=first==="source '"+origin+"'"||first==='source "'+origin+'"';
    check(file==='Gemfile'||explicit);
    const registries=explicit?[origin]:[];
    const pins=[];
    const version=/^(?:0|[1-9]\d{0,17})(?:\.(?:0|[1-9]\d{0,17})){2}$/;
    let group=null, start=0;
    for(const [index,raw] of lines.entries()){
      const line=raw.replace(/\r$/,'');
      if(explicit && (index===0 || (index===1 && line==='')))continue;
      const header=/^group :(development|test)(?:, :(development|test))? do$/.exec(line);
      if(header){
        check(group===null && header[1]!==header[2]);
        group=header.slice(1).filter(Boolean);
        start=pins.length;
      }else if(line==='end'){
        check(group && pins.length>start);
        group=null;
      }else{
        const match=/^(  )?gem (['"])([a-z][a-z0-9_-]*)\2, (['"])([0-9.]+)\4(?: #[a-zA-Z0-9 ._-]+)?$/.exec(line);
        check(match && Boolean(match[1])===Boolean(group) && version.test(match[5]));
        pins.push({index,group,name:match[3],quote:match[4],current:match[5],offset:line.indexOf(', ')+2});
      }
    }
    check(!group && pins.length>0 && new Set(pins.map(p=>p.name)).size===pins.length);
    const {extractPackageFile}=await import('./lib/modules/manager/bundler/extract.ts');
    async function inspect(source){
      const {deps,registryUrls}=await extractPackageFile(source);
      check(deps.length===pins.length && JSON.stringify(registryUrls)===JSON.stringify(registries));
      return deps.map((d,i)=>{
        const {index,group,name,current,quote}=pins[i];
        check(d.depName===name && d.datasource==='rubygems' && !d.skipReason && !d.registryUrls
          && d.currentValue===quote+current+quote
          && d.managerData?.lineNumber===index && JSON.stringify(d.depTypes??null)===JSON.stringify(group));
        return {file,name,current,datasource:'rubygems',manager:'bundler'};
      });
    }
    const dependencies=await inspect(request.contents);
    if(op==='extract')return {op,dependencies};
    const {dep,next}=request.update;
    const pos=dependencies.findIndex(row=>Object.entries(row).every(([k,v])=>dep[k]===v));
    check(pos>=0 && version.test(next) && next!==dep.current);
    const {default:ruby}=await import('./lib/modules/versioning/ruby/index.ts');
    const {index,quote,offset}=pins[pos];
    const currentValue=quote+dep.current+quote;
    check(ruby.matches(dep.current,currentValue));
    const target=ruby.getNewValue({currentValue,currentVersion:dep.current,newVersion:next,rangeStrategy:'auto'});
    check(target===quote+next+quote);
    lines[index]=lines[index].slice(0,offset)+target+lines[index].slice(offset+currentValue.length);
    const contents=lines.join('\n')+(request.contents.endsWith('\n')?'\n':'');
    pins[pos].current=next;
    await inspect(contents);
    return {op,contents};
  }
  if(file==='App.csproj'||file==='Directory.Packages.props'){
    // Whole-document fixture grammar. No MSBuild evaluation or lock handling.
    const eol=request.contents.includes('\r\n')?'\r\n':'\n';
    check(request.contents.length<=65536 && !/[\r\n]/.test(request.contents.replaceAll(eol,'')));
    const lines=request.contents.split(eol);
    if(lines.at(-1)==='')lines.pop();
    check(lines.length>=5 && lines.length<=68 && lines[0]==='<Project>' && lines[1]==='  <ItemGroup>'
      && lines.at(-2)==='  </ItemGroup>' && lines.at(-1)==='</Project>');
    const assets='runtime; build; native; contentfiles; analyzers; buildtransitive';
    const privateAssets=' PrivateAssets="all"';
    const pins=[],locations=[];
    for(let index=2;index<lines.length-2;index++){
      const m=/^    <(PackageReference|PackageVersion|GlobalPackageReference) Include="([A-Za-z][A-Za-z0-9_.-]*)"(?: Version="(\d+\.\d+\.\d+)")?(.*)$/.exec(lines[index]);
      check(m && (file==='App.csproj')===(m[1]==='PackageReference'));
      const [,tag,name,attribute,rest]=m;
      let current=attribute;
      if(rest==='>'){
        check(tag==='PackageReference');
        if(!attribute){
          const version=/^      <Version>(\d+\.\d+\.\d+)<\/Version>$/.exec(lines[++index]);
          check(version);
          current=version[1];
        }
        locations.push({index,prefix:attribute?'Version="':'<Version>'});
        check(lines[++index]==='      <PrivateAssets>all</PrivateAssets>');
        if(lines[index+1]==='      <IncludeAssets>'+assets+'</IncludeAssets>')index++;
        check(lines[++index]==='    </PackageReference>');
      }else{
        check(attribute && (rest===' />' || (tag!=='PackageVersion' &&
          (rest===privateAssets+' />' || rest===privateAssets+' IncludeAssets="'+assets+'" />'))));
        locations.push({index,prefix:'Version="'});
      }
      pins.push({file,name,current,datasource:'nuget',manager:'nuget'});
    }
    check(new Set(pins.map(p=>p.name.toLowerCase())).size===pins.length);
    const {GlobalConfig}=await import('./lib/config/global.ts');
    GlobalConfig.set({localDir:process.cwd()});
    const {extractPackageFile}=await import('./lib/modules/manager/nuget/extract.ts');
    async function confirm(source,expected){
      const {deps,lockFiles}=await extractPackageFile(source,file,{});
      check(!lockFiles?.length && deps.length===expected.length);
      // The pinned XML walker uses a stack. Join by unique package name
      // and return declaration order, never an upstream traversal index.
      const names=new Map(deps.map(d=>[d.depName,d]));
      for(const pin of expected){
        const d=names.get(pin.name);
        check(d && d.depType==='nuget' && d.datasource==='nuget' && !d.skipReason
          && !d.sharedVariableName && d.currentValue===pin.current);
      }
    }
    await confirm(request.contents,pins);
    if(op==='extract')return {op,dependencies:pins};
    const {dep,next}=request.update;
    const pos=pins.findIndex(row=>Object.entries(row).every(([k,v])=>dep[k]===v));
    check(pos>=0 && /^\d+\.\d+\.\d+$/.test(next) && next!==dep.current);
    const {default:nuget}=await import('./lib/modules/versioning/nuget/index.ts');
    const target=nuget.getNewValue({currentValue:dep.current,newVersion:next,rangeStrategy:'bump'});
    check(target===next);
    const {index,prefix}=locations[pos];
    lines[index]=lines[index].replace(prefix+dep.current,prefix+target);
    const contents=lines.join(eol)+(request.contents.endsWith(eol)?eol:'');
    pins[pos].current=target;
    await confirm(contents,pins);
    return {op,contents};
  }
  if(file==='go.mod'){
    check(!/^\s*replace\s/m.test(request.contents));
    const {extractPackageFile}=await import('./lib/modules/manager/gomod/extract.ts');
    const {deps:all}=extractPackageFile(request.contents);
    const floors=all.filter(d=>d.depType==='golang');
    check(floors.length<=1 && floors.every(d=>d.datasource==='golang-version' && d.depName==='go'
      && !d.skipReason && /^1\.\d+(?:\.\d+)?$/.test(d.currentValue)));
    // The Go language floor is not an editable module. Keep the manager's
    // original line numbers and use filtered rows for both matching and edits.
    const deps=all.filter(d=>d.depType!=='golang');
    check(deps.length>0 && new Set(deps.map(d=>d.depName)).size===deps.length);
    const dependencies=deps.map(d=>{
      check(d.datasource==='go' && ['require','indirect'].includes(d.depType) && !d.skipReason
        && typeof d.depName==='string' && typeof d.currentValue==='string');
      return {file,name:d.depName,current:d.currentValue,datasource:'go',manager:'gomod'};
    });
    if(op==='extract')return {op,dependencies};
    const {dep,next}=request.update;
    const matches=dependencies.flatMap((d,i)=>Object.entries(d).every(([k,v])=>dep[k]===v)?[i]:[]);
    check(matches.length===1 && /^v1[.][0-9]+[.][0-9]+$/.test(next) && next!==dep.current);
    const {updateDependency}=await import('./lib/modules/manager/gomod/update.ts');
    const contents=updateDependency({fileContent:request.contents,packageFile:file,
      upgrade:{...deps[matches[0]],newValue:next,updateType:'patch'}});
    check(typeof contents==='string' && contents!==request.contents);
    return {op,contents};
  }
  if(file==='pyproject.toml'){
    // Static three-section PEP 621 fixture. Run the manager's schema and
    // PEP 440 versioner without invoking project processors or lock discovery.
    check(request.contents.length<=1024);
    const lines=request.contents.split('\n');
    check(lines.length===9 && lines[0]==='[project]' && lines[1]==='name="demo"'
      && lines[2]==='version="1.0.0"' && lines[4]==='[project.optional-dependencies]'
      && lines[6]==='[dependency-groups]' && lines[8]==='');
    const version=/^(?:0|[1-9]\d{0,5})(?:\.(?:0|[1-9]\d{0,5})){2}$/;
    const indexes=[3,5,7];
    const pins=indexes.map((index,i)=>{
      const m=/^(dependencies|docs|qa)=\["([a-z][a-z0-9]{0,47})==([\d.]+)"\]$/.exec(lines[index]);
      check(m && m[1]===['dependencies','docs','qa'][i] && version.test(m[3]));
      return {file,name:m[2],current:m[3],manager:'pep621',datasource:'pypi'};
    });
    check(new Set(pins.map(d=>d.name)).size===3);
    const {parse,massage}=await import('./lib/util/toml.ts');
    const {PyProject}=await import('./lib/modules/manager/pep621/schema.ts');
    const {api}=await import('./lib/modules/versioning/pep440/index.ts');
    function confirm(source){
      const data=PyProject.parse(parse(massage(source)));
      const rows=[data.project.dependencies,data.project['optional-dependencies'],data['dependency-groups']];
      for(const [i,row] of rows.entries()){
        check(row.length===1);
        const d=row[0], pin=pins[i];
        check(d.packageName===pin.name && d.depName===pin.name && d.datasource===pin.datasource
          && d.currentVersion===pin.current && d.currentValue==='=='+pin.current && !d.skipReason
          && d.depType===['project.dependencies','project.optional-dependencies','dependency-groups'][i]
          && d.managerData?.depGroup===[undefined,'docs','qa'][i]);
      }
    }
    confirm(request.contents);
    if(op==='extract')return {op,dependencies:pins};
    const {dep,next}=request.update;
    const pos=pins.findIndex(row=>Object.entries(row).every(([k,v])=>dep[k]===v));
    check(pos>=0 && version.test(next) && next!==dep.current);
    const target=api.getNewValue({currentValue:'=='+dep.current,currentVersion:dep.current,
                                  newVersion:next,rangeStrategy:'bump'});
    check(target==='=='+next);
    const index=indexes[pos];
    lines[index]=lines[index].replace('=='+dep.current,target);
    const contents=lines.join('\n');
    pins[pos].current=next;
    confirm(contents);
    return {op,contents};
  }
  if(file==='requirements.txt'){
    // Only unambiguous literal PyPI pins. Never invoke a resolver, import a
    // requirements file or attempt to regenerate a hash.
    check(request.contents.length<=(1<<20) && !/--(?:hash|require-hashes)/.test(request.contents));
    const version=/^(?:0|[1-9]\d{0,17})(?:\.(?:0|[1-9]\d{0,17})){2}$/;
    const pin=/^(([a-z][a-z0-9-]{0,127})(?:\[[a-z][a-z0-9_-]{0,31}(?:,[a-z][a-z0-9_-]{0,31}){0,7}\])?==)([0-9.]+)(?: ; (?:python_version >= "\d{1,2}\.\d{1,2}"|sys_platform == '[a-z]{1,24}'))?(?: #[^\r\n]*)?$/;
    const rows=[];
    for(const line of request.contents.matchAll(/^([^\r\n]+)\r?$/gm)){
      if(line[1].startsWith('#'))continue;
      const match=pin.exec(line[1]);
      check(match && version.test(match[3]) && rows.length<4096);
      rows.push({name:match[2],current:match[3],offset:line.index+match[1].length});
    }
    check(rows.length>0 && !/\r(?!\n)|[\u2028\u2029]/.test(request.contents));
    const {GlobalConfig}=await import('./lib/config/global.ts');
    GlobalConfig.set({localDir:process.env.RENOVO_SCRATCH});
    const {extractPackageFile}=await import('./lib/modules/manager/pip_requirements/extract.ts');
    const {deps}=extractPackageFile(request.contents);
    check(deps.length===rows.length && new Set(deps.map(d=>d.packageName)).size===rows.length);
    const dependencies=deps.map((d,i)=>{
      check(d.datasource==='pypi' && d.packageName===d.depName && !d.skipReason &&
        d.currentValue==='=='+d.currentVersion && rows[i].name===d.depName && rows[i].current===d.currentVersion);
      return {file,name:d.packageName,current:d.currentVersion,datasource:'pypi',manager:'pip_requirements'};
    });
    if(op==='extract')return {op,dependencies};
    const {dep,next}=request.update;
    const depIndex=dependencies.findIndex(row=>Object.entries(row).every(([k,v])=>dep[k]===v));
    check(depIndex>=0 && version.test(next) && dep.current!==next);
    const {offset}=rows[depIndex];
    const expected=request.contents.slice(0,offset)+next+request.contents.slice(offset+dep.current.length);
    const {doAutoReplace}=await import('./lib/workers/repository/update/branch/auto-replace.ts');
    const upgrade={...deps[depIndex],depIndex,manager:'pip_requirements',packageFile:file,
      newValue:'=='+next,newVersion:next};
    const contents=await doAutoReplace(upgrade,request.contents,false);
    check(contents===expected);
    check(readFileSync(process.env.RENOVO_SCRATCH+'/requirements.txt','utf8')===contents);
    return {op,contents};
  }
  if(file==='Cargo.toml'){
    const {GlobalConfig}=await import('./lib/config/global.ts');
    GlobalConfig.set({localDir:process.env.RENOVO_SCRATCH});
    const {extractPackageFile}=await import('./lib/modules/manager/cargo/extract.ts');
    const {deps}=await extractPackageFile(request.contents,file);
    const dependencies=deps.map(d=>{
      // Wire identity is the registry crate. Keep Renovate's declaration
      // alias on the original record for its source-aware replacement.
      const name=d.packageName??d.depName;
      check(d.datasource==='crate' && !d.skipReason && !d.managerData?.registryName && !d.registryUrls
        && typeof d.depName==='string' && d.depName.length>0 && typeof name==='string' && name.length>0
        && typeof d.currentValue==='string' && d.currentValue.length>0);
      return {file,name,current:d.currentValue,datasource:'crate',manager:'cargo'};
    });
    if(op==='extract')return {op,dependencies};
    const {dep,next}=request.update;
    const matches=dependencies.flatMap((d,i)=>Object.entries(d).every(([k,v])=>dep[k]===v)?[i]:[]);
    check(matches.length===1 && /^=?[0-9]+[.][0-9]+[.][0-9]+$/.test(next));
    const depIndex=matches[0];
    deps[depIndex].packageName ??= deps[depIndex].depName;
    const {doAutoReplace}=await import('./lib/workers/repository/update/branch/auto-replace.ts');
    const upgrade={...deps[depIndex],depIndex,manager:'cargo',packageFile:file,
      newValue:next,newVersion:next.replace(/^=/,'')};
    const contents=await doAutoReplace(upgrade,request.contents,false);
    check(typeof contents==='string' && contents!==request.contents);
    check(readFileSync(process.env.RENOVO_SCRATCH+'/Cargo.toml','utf8')===contents);
    return {op,contents};
  }
  check(file==='package.json');
  const {extractPackageJson}=await import('./lib/modules/manager/npm/extract/common/package-file.ts');
  function packageTool(parsed){
    const nested=Object.hasOwn(parsed,'devEngines');
    if(!nested && !Object.hasOwn(parsed,'packageManager'))return;
    let name,version,onFail;
    if(nested){
      check(!Object.hasOwn(parsed,'packageManager') && Object.keys(parsed.devEngines).length===1);
      const tool=parsed.devEngines.packageManager;
      check(Object.keys(tool).every(k=>['name','version','onFail'].includes(k)));
      ({name,version,onFail}=tool);
      check([undefined,'warn','ignore','error'].includes(onFail));
    }else{
      const parts=parsed.packageManager.split('@');
      check(parts.length===2);
      [name,version]=parts;
    }
    check(['npm','pnpm','bun','yarn'].includes(name) && typeof version==='string'
      && /^\d/.test(version) && npmPin.test(version));
    const registry=name==='yarn' && Number(version.split('.')[0])>1?'@yarnpkg/cli-dist':name;
    return {name,registry,version,onFail,section:nested?'devEngines.packageManager':'packageManager'};
  }
  function observe(source){
    const parsed=JSON.parse(source);
    check(Object.keys(parsed).every(k=>['name','private','version','dependencies','devDependencies','packageManager','devEngines'].includes(k)));
    if(Object.hasOwn(parsed,'private'))check(typeof parsed.private==='boolean');
    if(Object.hasOwn(parsed,'name'))check(typeof parsed.name==='string' && /^[a-z][a-z0-9-]{0,63}$/.test(parsed.name));
    if(Object.hasOwn(parsed,'version'))check(typeof parsed.version==='string' && /^\d{1,6}\.\d{1,6}\.\d{1,6}$/.test(parsed.version));
    const tool=packageTool(parsed);
    let checkedTool=false;
    const {deps}=extractPackageJson(parsed,file);
    const dependencies=deps.map(d=>{
      d.packageName ??= d.depName;
      check(d.datasource==='npm' && typeof d.currentValue==='string');
      if(d.depType==='packageManager' || d.depType==='devEngines.packageManager'){
        check(tool && !checkedTool && !d.skipReason && !d.npmPackageAlias && d.depType===tool.section
          && d.depName===tool.name && d.packageName===tool.registry && d.currentValue===tool.version);
        checkedTool=true;
      }else if(d.npmPackageAlias===true){
        const validName=/^(?:@[A-Za-z0-9._-]{1,100}\/)?[A-Za-z0-9._-]{1,100}$/;
        check(!d.skipReason && typeof d.depName==='string' && typeof d.packageName==='string'
          && npmPin.test(d.currentValue) && validName.test(d.packageName)
          && validName.test(d.depName) && ['dependencies','devDependencies'].includes(d.depType)
          && parsed[d.depType]?.[d.depName]==='npm:'+d.packageName+'@'+d.currentValue);
      }else{
        check(d.packageName===d.depName && !d.currentValue.startsWith('npm:'));
      }
      return {file,name:d.packageName,current:d.currentValue,datasource:'npm',manager:'npm'};
    });
    check(checkedTool===Boolean(tool));
    return {deps,dependencies,name:parsed.name,version:parsed.version,isPrivate:parsed.private,onFail:tool?.onFail};
  }
  const {deps,dependencies,name,version,isPrivate,onFail}=observe(request.contents);
  if(op==='extract')return {op,dependencies};
  const {dep}=request.update;
  const matches=dependencies.flatMap((d,i)=>Object.entries(d).every(([k,v])=>dep[k]===v)?[i]:[]);
  check(matches.length===1 && typeof npmValue==='string');
  const pos=matches[0];
  const {updateDependency}=await import('./lib/modules/manager/npm/update/dependency/index.ts');
  const contents=updateDependency({fileContent:request.contents,packageFile:file,
      upgrade:{...deps[pos],newValue:npmValue}});
  check(typeof contents==='string');
  const result=observe(contents);
  check(result.name===name && result.version===version && result.isPrivate===isPrivate && result.onFail===onFail);
  const {deps:updated,dependencies:after}=result;
  dependencies[pos].current=npmValue;
  check(after.length===dependencies.length
    && deps.every((d,i)=>d.depType===updated[i].depType && d.depName===updated[i].depName
      && d.npmPackageAlias===updated[i].npmPackageAlias)
    && dependencies.every((d,i)=>Object.entries(d).every(([k,v])=>after[i][k]===v)));
  return {op,contents};
}
let result;
try{result={Ok:await respond()}}catch{result={Err:'rejected'}}
const reply=result=>JSON.stringify({schema:1,id:JSON.rawJSON(id),result});
const encoded=reply(result);
const out=Buffer.byteLength(encoded)>limit?reply({Err:'rejected'}):encoded;
writeFileSync(1,out);
"""


def launcher(root, peer, *, writable=None, pip_policy=False, bun_locks=()):
    require(len(bun_locks) <= 2 and (not bun_locks or writable is None))
    approved = [hashlib.sha256(body.encode()).hexdigest() for body in bun_locks]
    require(not pip_policy or writable == "requirements.txt")
    require(writable in (None, "Cargo.toml", "requirements.txt"))
    node = shutil.which("node")
    require(node and Path(node).is_absolute())
    # All paths are selected by the operator. No shell or repository settings.
    script = f"const pipPolicy={json.dumps(pip_policy)};\n" + PROBE
    args = [node, "--permission", "--allow-fs-read=.", "--input-type=module", "-e", script]
    peer.write_text(f"""#!/usr/bin/python3 -IS
import os, sys
if sys.argv[1:] != ['provider']:
    sys.exit(1)
allow_metadata = {not pip_policy!r}
bun_locks = {approved!r}
{ADMISSION}
scratch = os.getcwd()
os.chdir({str(root)!r})
args = {args!r}
writable = {writable!r}
if writable is not None and manifest == writable:
    args[2:2] = ['--allow-fs-read=' + scratch]
    if operation == 'edit':
        args[2:2] = ['--allow-fs-write=' + scratch + '/' + writable]
os.execve(args[0], args, {{'RENOVO_SCRATCH':scratch, 'RENOVATE_X_IGNORE_RE2':'true', 'LOG_LEVEL':'fatal'}})
""")
    peer.chmod(0o500)


def inventory_vector(source, body, versions):
    request = dict(op="releases", datasource=source, body=body)
    result = {"Err": "rejected"} if versions is None else {"Ok": dict(op="releases", versions=versions)}
    return request, result


def npm_page_vectors():
    for body, versions in [
        ('{"versions":{}}', []),
        ('{"versions":{"2.0.0":{"version":"2.0.0","deprecated":"old"},"1.0.0":{}}}', ["1.0.0", "2.0.0"]),
        (r'{"versions":{"\ud800\udc00":{},"\ue000":{}},"weight":-1.25}', ["\ue000", "\U00010000"]),
        ('{"versions":{"1.0.0":{},"2.0.0":{"version":"3.0.0"}}}', None),
        ('{"versions":{"1.0.0":null}}', None),
        ('{"versions":{"1.0.0":{"version":42}}}', None),
        ('{"versions":{"":{}}}', None),
        (r'{"versions":{"\u00a0":{}}}', None),
        ('{"versions":{"a b":{}}}', ["a b"]),
        (r'{"versions":{"a\u0085b":{}}}', None),
        (r'{"versions":{"x":{},"\u0078":{}}}', None),
        (r'{"versions":{"1.0.0":{"dist":{"a":1,"\u0061":2}}}}', None),
        ('{"versions":{},"weight":1e9999}', None),
        (r'{"versions":{},"note":"\ud800"}', None),
    ]:
        yield inventory_vector("npm", body, versions)


def registry_page_vectors():
    for source, body, versions in [
        ("pypi", '{"releases":{"2":[{"yanked":true},{}],"1":[],"0":[{"yanked":true}]}}', ["2"]),
        ("pypi", '{"releases":{"1":[{},{"yanked":"false"}]}}', None),
        ("pypi", '{"releases":{"1":[{}],"2":{}}}', None),
        ("pypi", '{"releases":{"1":[{"yanked":false},null]}}', None),
        ("crate", '{"versions":[{"num":"2","yanked":true},{"num":"1","yanked":false}]}', ["1"]),
        ("crate", '{"versions":[{"num":"1","yanked":false},{"num":"2"}]}', None),
        ("crate", '{"versions":[{"num":"1","yanked":0}]}', None),
        ("crate", '{"versions":[{"yanked":true}]}', None),
        ("rubygems", '[{"number":"2","yanked":true},{"number":"1"},{"number":"1"}]', ["1"]),
        ("rubygems", '[{"number":"1"},{"number":"2","yanked":null}]', None),
        ("rubygems", '[{"number":"1"},{"number":2}]', None),
        ("rubygems", '{"versions":[]}', None),
        ("nuget", '{"versions":["2","10","2"]}', ["10", "2"]),
        ("nuget", '{"versions":["1",2]}', None),
        ("nuget", '{"versions":["1",""]}', None),
        ("nuget", '{"versions":{}}', None),
    ]:
        yield inventory_vector(source, body, versions)


def docker_go_vectors():
    for source, body, versions in [
        ("docker", '{"tags":null}', []),
        ("docker", '{"tags":["2","1","2"]}', ["1", "2"]),
        ("docker", '{"results":[{"name":"b"},{"name":"a"}]}', ["a", "b"]),
        ("docker", '{"tags":[{"name":"x"}],"has_additional":true}', ["x"]),
        ("docker", '{"tags":[{"name":"x"}]}', None),
        ("docker", '{"tags":["x"],"has_additional":false}', None),
        ("docker", '{"tags":[],"results":[]}', None),
        ("docker", '{"tags":["ok",null]}', None),
        ("docker", '{"results":[{"name":"ok"},{}]}', None),
        ("docker", '{"tags":[],"has_additional":0}', None),
        ("go", '', []),
        ("go", 'v2.0.0+incompatible\r\nv1.0.0\nv1.0.0', ["v1.0.0", "v2.0.0+incompatible"]),
        ("go", 'v0.1.2-rc.1+build.02\n', ["v0.1.2-rc.1+build.02"]),
        ("go", 'v1.0.0\nv2.0.0-01\n', None),
        ("go", 'v1.0.0\n\n', None),
        ("go", 'v1.0.0\r', None),
        ("go", 'v01.0.0\n', None),
        ("go", 'v18446744073709551616.0.0\n', None),
        ("go", 'v1.2.3+build..2', None),
        ("go", '1.2.3', None),
        ("go", 'v18446744073709551615.0.0', ["v18446744073709551615.0.0"]),
        ("go", 'v1.2.3-001x+00\r\n', ["v1.2.3-001x+00"]),
        ("go", 'v1.2.3\r\r\n', None),
        ("go", '\nv1.2.3', None),
        ("go", 'v1.2.3-rc..1', None),
        ("go", 'v1.2.3\nv0.0.1+build.\n', None),
    ]:
        yield inventory_vector(source, body, versions)


def npm_edit_vectors():
    for current, target, expected in [
        ("1.0.0", "", None), ("1.0.0", "latest", None),
        ("1.0.0", "npm:other@1.1.0", None), ("^1.0.0", "~1.1.0", None),
        ("^1.0.0", "1.1.0", "^1.1.0"), ("~1.0.0", "~1.0.1", "~1.0.1"),
    ]:
        dep = dict(file="package.json", name="demo", manager="npm", datasource="npm", current=current)

        def manifest(value):
            return json.dumps({"dependencies": {"demo": value, "keep": "2.0.0"}}, separators=(",", ":"))

        request = dict(op="edit", contents=manifest(current), update=dict(dep=dep, next=target))
        result = {"Err": "rejected"} if expected is None else {"Ok": dict(op="edit", contents=manifest(expected))}
        yield request, result


def check_vectors(binary, peer, directory, vectors):
    count = 0
    for request, expected in vectors:
        frame = dict(id=99, min_schema=1, max_schema=1, request=request)
        for program in (binary, peer):
            proc = wire_exchange(program, directory, json.dumps(frame).encode())
            require(not proc.returncode and not proc.stderr)
            require(load(proc.stdout) == dict(schema=1, id=99, result=expected))
        count += 1
    return count


def mixed_pip_snapshot():
    config = {"groupName": "python", "customManagers": [{
        "customType": "regex", "managerFilePatterns": ["requirements.txt"],
        "matchStrings": ["# (?<depName>local-tool)=(?<currentValue>[0-9.]+)"],
        "datasourceTemplate": "pypi",
    }]}
    return dict(config=json.dumps(config),
                files={"requirements.txt": "# local-tool=7.0.0\nalpha==1.2.3\nwidget==2.0.0\n"},
                releases={"pypi:alpha": ["1.2.4"], "pypi:widget": ["2.0.1"], "pypi:local-tool": ["7.0.1"]})


# Separate from protocol traffic. The pinned reference consumes only the
# synthetic fixture defined above, never a caller's repository policy.
MIXED_REPLAY = r"""
import {readFileSync, writeFileSync} from 'node:fs';
import {init} from './lib/logger/index.ts';
await init();
const {GlobalConfig}=await import('./lib/config/global.ts');
const {extractPackageFile:pip}=await import('./lib/modules/manager/pip_requirements/extract.ts');
const {extractPackageFile:regex}=await import('./lib/modules/manager/custom/regex/index.ts');
const {doAutoReplace}=await import('./lib/workers/repository/update/branch/auto-replace.ts');
const {files,config,releases}=JSON.parse(readFileSync(0,'utf8'));
const custom=JSON.parse(config).customManagers[0];
const file='requirements.txt';
const root=process.env.RENOVO_SCRATCH;
GlobalConfig.set({localDir:root});
const traces=[];
for(const order of [['local-tool','alpha','widget'],['alpha','widget','local-tool']]){
  let source=files[file];
  writeFileSync(root+'/'+file,source);
  const steps=[];
  for(const name of order){
    const local=name==='local-tool';
    const data=local ? await regex(source,file,custom) : await pip(source);
    const index=data.deps.findIndex(d=>d.depName===name);
    const dep=data.deps[index];
    if(!dep || dep.skipReason || dep.datasource!=='pypi' || data.deps.length!==(local?1:2))
      throw Error('unexpected declaration');
    const target=releases['pypi:'+name][0];
    const upgrade={...(local?custom:{}),...dep,depIndex:index,packageFile:file,
      manager:local?'regex':'pip_requirements',newValue:local?target:'=='+target,newVersion:target};
    const next=await doAutoReplace(upgrade,source,false);
    if(typeof next!=='string' || next===source || readFileSync(root+'/'+file,'utf8')!==next)
      throw Error('unexpected edit');
    steps.push(next);
    source=next;
  }
  traces.push(steps);
}
console.log(JSON.stringify({traces}));
"""


def mixed_reference(root):
    node = shutil.which("node")
    require(node and Path(node).is_absolute())
    with tempfile.TemporaryDirectory() as scratch:
        path = str(Path(scratch, "requirements.txt"))
        probe = subprocess.run(
            [node, "--permission", "--allow-fs-read=.",
             "--allow-fs-read=" + scratch, "--allow-fs-write=" + path,
             "--input-type=module", "-e", MIXED_REPLAY],
            env={"RENOVO_SCRATCH": scratch, "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
            input=json.dumps(mixed_pip_snapshot()).encode(), cwd=root, timeout=90,
            check=True, capture_output=True,
        )
        return load(probe.stdout)["traces"]


def compare_mixed_steps(traces, patch):
    original = mixed_pip_snapshot()
    source = original["files"]["requirements.txt"]
    previous = {"local-tool": "7.0.0", "alpha": "1.2.3", "widget": "2.0.0"}
    for trace, order in zip(traces, [list(previous), ["alpha", "widget", "local-tool"]], strict=True):
        expected = source
        catalog = {"pypi:" + key: [version] for key, version in previous.items()}
        for observed, key in zip(trace, order, strict=True):
            package = "pypi:" + key
            catalog[package] = original["releases"][package]
            expected = expected.replace(previous[key], catalog[package][0])
            require(observed == expected)
            require(patch(dict(original, releases=catalog.copy())) == {"requirements.txt": expected})
    return 6


def check_mixed_orders(root, binary, directory):
    def patch(data):
        result = subprocess.run([binary, "patch", "python"], input=json.dumps(data).encode(),
                                env={}, cwd=directory, capture_output=True, timeout=30, check=True)
        require(not result.stderr)
        return load(result.stdout)

    return compare_mixed_steps(mixed_reference(root), patch)


def check_mixed_pip(binary, peer, directory):
    data = json.dumps(mixed_pip_snapshot()).encode()
    result = subprocess.run([binary, "check-provider", peer], input=data, env={}, cwd=directory,
                            capture_output=True, timeout=90, check=True)
    require(not result.stderr)
    report = load(result.stdout)
    require(report == dict(schema=1, manifests=1, dependencies=2, groups=1, edits=2, custom_dependencies=1))
    patch = subprocess.run([binary, "patch", "python"], input=data, env={}, cwd=directory,
                           capture_output=True, timeout=30, check=True)
    require(not patch.stderr and load(patch.stdout) == {
        "requirements.txt": "# local-tool=7.0.1\nalpha==1.2.4\nwidget==2.0.1\n",
    })
    return report


def dockerfile_snapshot(*, updated=False, frontend=False):
    tag = "1.2.4" if updated else "1.2.3"
    build = "1.2.3" if frontend else tag
    source = (f"FROM example/build:{build} AS build\nFROM example/app:{tag}\n"
              "COPY --from=build /output /target\n")
    releases = {"docker:example/build": ["1.2.4"], "docker:example/app": ["1.2.4"]}
    config = {"groupName": "images"}
    if frontend:
        source = f"# syntax=docker/dockerfile:{tag}\n" + source
        releases["docker:docker/dockerfile"] = ["1.2.4"]
        config["packageRules"] = [{"matchDepTypes": ["stage"], "enabled": False}]
    return dict(config=json.dumps(config), files={"Dockerfile": source}, releases=releases)


def marker_snapshot(*, updated=False):
    alpha, widget = ("1.2.4", "2.0.1") if updated else ("1.2.3", "2.0.0")
    source = ("# python pins\r\n"
              f'alpha[cli,tests]=={alpha} ; python_version >= "3.9" # keep 1.2.3\r\n'
              f"widget=={widget} ; sys_platform == 'linux' # keep 2.0.0\r\n")
    return dict(config='{"groupName":"python"}', files={"requirements.txt": source},
                releases={"pypi:alpha": ["1.2.4"], "pypi:widget": ["2.0.1"]})


def check_two_edits(binary, peer, directory, initial, expected, group, dependencies, *, patch_files=None):
    reports = []
    for updated, snapshot in enumerate((initial, expected)):
        data = json.dumps(snapshot).encode()
        result = subprocess.run([binary, "check-provider", peer], input=data,
                                env={}, cwd=directory, capture_output=True, timeout=90, check=True)
        require(not result.stderr)
        report = load(result.stdout)
        require(report == dict(schema=1, manifests=len(snapshot["files"]), dependencies=dependencies,
                               groups=0 if updated else 1, edits=0 if updated else 2, custom_dependencies=0))
        reports.append(report)
        if not updated:
            patch = subprocess.run([binary, "patch", group], input=data, env={}, cwd=directory,
                                   capture_output=True, timeout=30, check=True)
            target = expected["files"] if patch_files is None else patch_files
            require(not patch.stderr and load(patch.stdout) == target)
    return reports


def check_dockerfile(binary, peer, directory, *, frontend=False):
    return check_two_edits(binary, peer, directory, dockerfile_snapshot(frontend=frontend),
                           dockerfile_snapshot(updated=True, frontend=frontend), "images", 3 if frontend else 2)


def check_mixed_manifests(binary, peer, directory):
    data = edit_oracle.SNAPSHOT.read_bytes()
    reference = load(edit_oracle.REFERENCE.read_bytes())
    edit_oracle.validate(data, reference)
    reports = []
    for updates in (4, 0):
        result = subprocess.run([binary, "check-provider", peer], input=data,
                                env={}, cwd=directory, capture_output=True, timeout=90, check=True)
        require(not result.stderr)
        report = load(result.stdout)
        require(report == dict(schema=1, manifests=2, dependencies=4, groups=int(updates > 0),
                               edits=updates, custom_dependencies=0))
        reports.append(report)
        if updates:
            patch = subprocess.run([binary, "patch", "edits"], input=data, env={}, cwd=directory,
                                   capture_output=True, timeout=30, check=True)
            require(not patch.stderr and load(patch.stdout) == reference["edits"])
            data = json.dumps(dict(load(data), files=reference["edits"])).encode()
    return reports


def check_bundler(binary, peer, directory):
    snapshot = dict(config="{groupName:'ruby'}", files={"Gemfile": "gem 'rack', '1.2.3'\ngem 'rake', '2.0.0'\n"},
                    releases={"rubygems:rack": ["1.2.4"], "rubygems:rake": ["2.0.1"]})
    result = subprocess.run([binary, "check-provider", peer], input=json.dumps(snapshot).encode(),
                            env={}, cwd=directory, capture_output=True, timeout=90, check=True)
    require(not result.stderr)
    report = load(result.stdout)
    require(report == dict(schema=1, manifests=1, dependencies=2, groups=1, edits=2, custom_dependencies=0))
    return report


def ruby_group_snapshot(*, updated=False):
    version = "1.2.4" if updated else "1.2.3"
    source = ("gem 'rack', '1.2.3' # retain\r\n"
              "group :development, :test do\r\n"
              f'  gem "rake", "{version}" # keep 1.2.3\r\n'
              f"  gem 'rspec', '{version}'\r\nend\r\n")
    config = dict(groupName="ruby", packageRules=[dict(matchPackageNames=["rack"], enabled=False)])
    return dict(config=json.dumps(config), files={"Gemfile": source},
                releases={"rubygems:" + key: ["1.2.4"] for key in ("rack", "rake", "rspec")})


def ruby_projects_snapshot(*, updated=False):
    version = "1.2.4" if updated else "1.2.3"
    files = {
        "apps/api/Gemfile": f"source 'https://rubygems.org'\n\ngem 'rack', '{version}'\n",
        "apps/web/Gemfile": ('source "https://rubygems.org"\r\n'
                             f'gem "rack", "{version}"\r\n'
                             'gem "rake", "1.2.3" # retain\r\n'),
    }
    rule = dict(matchFileNames=["apps/web/Gemfile"], matchPackageNames=["rake"], enabled=False)
    return dict(config=json.dumps(dict(groupName="ruby", packageRules=[rule])), files=files,
                releases={"rubygems:rack": ["1.2.4"], "rubygems:rake": ["1.2.4"]})


def nuget_snapshot(*, updated=False):
    version = "1.0.1" if updated else "1.0.0"
    return dict(
        config='{"groupName":"dotnet"}',
        files={
            "App.csproj": (
                '<Project>\n  <ItemGroup>\n'
                f'    <PackageReference Include="Alpha" Version="{version}" />\n'
                '    <PackageReference Include="Retained" Version="1.0.0" />\n'
                '  </ItemGroup>\n</Project>\n'),
            "Directory.Packages.props": (
                '<Project>\n  <ItemGroup>\n'
                f'    <PackageVersion Include="Beta" Version="{version}" />\n'
                '  </ItemGroup>\n</Project>\n'),
        },
        releases={"nuget:Alpha": ["1.0.1"], "nuget:Retained": ["1.0.0"], "nuget:Beta": ["1.0.1"]})


def check_nuget(binary, peer, directory):
    reports = []
    for updated in (False, True):
        snapshot = nuget_snapshot(updated=updated)
        result = subprocess.run([binary, "check-provider", peer], input=json.dumps(snapshot).encode(),
                                env={}, cwd=directory, capture_output=True, timeout=90, check=True)
        require(not result.stderr)
        report = load(result.stdout)
        require(report == dict(schema=1, manifests=2, dependencies=3, groups=0 if updated else 1,
                               edits=0 if updated else 2, custom_dependencies=0))
        reports.append(report)
    return reports


def edit_snapshot(name, *, updated=False):
    fixture = Path(__file__).resolve().parents[1] / "fixtures" / name
    snapshot = load(fixture.read_bytes())
    expected = snapshot.pop("updated")
    if updated:
        snapshot["files"] = expected
    return snapshot


def nuget_assets_snapshot(*, updated=False):
    return edit_snapshot("nuget-assets.json", updated=updated)


def check_bun_rebound(binary, root, directory):
    import bun_oracle

    pairs = bun_oracle.evidence()
    initial, updated = (bun_oracle.fixture(pairs, ids) for ids in ((), (0, 1)))
    reference = load(bun_oracle.CAPTURE.read_bytes())
    require(reference["revision"] == bun_oracle.REVISION)
    require(reference["evidence_sha256"] == hashlib.sha256(bun_oracle.RECEIPTS.read_bytes()).hexdigest())
    row = reference["results"][bun_oracle.CASES.index((0, 1))]
    require(row["lockFiles"] == ["bun.lock"] and row["manifest"] == updated["package.json"])
    peer = Path(directory) / "bun-peer"
    launcher(root, peer, bun_locks=(initial["bun.lock"], updated["bun.lock"]))
    common = dict(config='{"groupName":"weekly","enabledManagers":["bun"]}',
                  releases={"npm:" + name: ["1.1.0"] for name in bun_oracle.NAMES})
    return check_two_edits(binary, peer, directory, dict(files=initial, **common), dict(files=updated, **common),
                           "weekly", 2, patch_files={"package.json": row["manifest"]})


def npm_tool_snapshot(*, nested, updated=False):
    manifest = dict(name="demo", version="1.0.0", dependencies={"widget": "1.1.0" if updated else "1.0.0"})
    if nested:
        registry, target = "pnpm", "9.2.0"
        manifest["devEngines"] = {"packageManager": {
            "onFail": "warn", "version": target if updated else "9.1.0", "name": registry,
        }}
    else:
        registry, target = "@yarnpkg/cli-dist", "4.2.0"
        manifest["packageManager"] = "yarn@" + (target if updated else "4.1.0")
    return dict(config='{"groupName":"toolchain"}',
                files={"package.json": json.dumps(manifest, separators=(",", ":")) + "\n"},
                releases={"npm:" + registry: [target], "npm:widget": ["1.1.0"]})


def mise_snapshot(*, updated=False):
    return edit_snapshot("mise-profile.json", updated=updated)


def precommit_snapshot(*, updated=False):
    return edit_snapshot("precommit-profile.json", updated=updated)


def gitlab_snapshot(*, updated=False):
    return edit_snapshot("gitlab-include-profile.json", updated=updated)


def actions_snapshot(*, updated=False):
    return edit_snapshot("actions-peer-profile.json", updated=updated)


def npm_alias_snapshot(*, updated=False):
    return edit_snapshot("npm-alias-profile.json", updated=updated)


def bun_runtime_snapshot(*, updated=False):
    return edit_snapshot("bun-runtime-profile.json", updated=updated)


def cargo_alias_snapshot(*, updated=False):
    return edit_snapshot("cargo-alias-profile.json", updated=updated)


def pep621_snapshot(*, updated=False):
    return edit_snapshot("pep621-profile.json", updated=updated)


def docker_external_snapshot(*, updated=False):
    return edit_snapshot("dockerfile-platform.json", updated=updated)


def go_mixed_snapshot():
    return dict(
        config=json.dumps({"groupName": "modules", "packageRules": [
            {"matchManagers": ["gomod"], "matchDepTypes": ["indirect"], "enabled": False},
            {"matchManagers": ["gomod"], "matchDepTypes": ["indirect"],
             "matchPackageNames": ["example.org/active"], "enabled": True}
        ]}),
        files={"go.mod": ("module example.invalid/test\n\ngo 1.24\n\n"
                          "require example.org/direct v1.2.3\n\nrequire (\n"
                          "\texample.org/active v1.2.3 // indirect\n"
                          "\texample.org/held v1.2.3 // indirect\n)\n")},
        releases={"go:example.org/" + name: ["v1.2.4"] for name in ("direct", "active", "held")})


def check_go_mixed(binary, peer, directory):
    sample = go_mixed_snapshot()
    reports = []
    for edits in (2, 0):
        result = subprocess.run([binary, "check-provider", peer], input=json.dumps(sample).encode(),
                                env={}, cwd=directory, capture_output=True, timeout=90, check=True)
        require(not result.stderr)
        report = load(result.stdout)
        require(report == dict(schema=1, manifests=1, dependencies=3, groups=int(edits > 0), edits=edits,
                               custom_dependencies=0))
        reports.append(report)
        if edits:
            source = sample["files"]["go.mod"]
            sample["files"]["go.mod"] = source.replace("v1.2.3", "v1.2.4", 2)
    return reports


def run(root, binary, mark=lambda _code: None):
    verify(root)
    fixture = Path(__file__).resolve().parents[1] / "fixtures/oracle/groups.snapshot.json"
    with tempfile.TemporaryDirectory() as directory:
        peer = Path(directory) / "peer"
        launcher(root, peer)
        # Failure codes are based solely on fixed stages and synthetic vector
        # positions. The runner suppresses both child streams on failure.
        mark(11)
        wire_exchanges = verify_wire(peer, strict=True, before=lambda index: mark(20 + index))
        mark(40)
        require(wire_exchanges == 18 and verify_wire(binary, strict=True, before=lambda index: mark(41 + index)) == 18)
        mark(78)
        boundaries = verify_boundaries(peer)
        require(boundaries == 16)
        mark(79)
        require(verify_boundaries(binary, malformed_stderr=b"renovo: invalid provider request\n") == boundaries)
        mark(60)
        result = subprocess.run([binary, "check-provider", peer], input=fixture.read_bytes(),
                                env={}, cwd=directory, capture_output=True, timeout=90, check=True)
        require(not result.stderr)
        report = load(result.stdout)
        require(report == dict(schema=1, manifests=1, dependencies=5, groups=2, edits=4,
                               custom_dependencies=0))
        def exchange(request):
            data = json.dumps(dict(id=77, min_schema=1, max_schema=1, request=request)).encode()
            proc = subprocess.run([peer, "provider"], cwd=directory, input=data,
                                  capture_output=True, env={}, timeout=60, check=True)
            msg = load(proc.stdout)
            require(msg == dict(schema=1, id=77, result=msg["result"]))
            return msg["result"]

        mark(61)
        page = json.dumps({"versions": {"1.1.0": {}, "1.0.0": {}}})
        require(exchange(dict(op="releases", datasource="npm", body=page))
                == {"Ok": dict(op="releases", versions=["1.0.0", "1.1.0"])})
        dep = dict(name="alpha", manager="npm", datasource="npm", file="package.json", current="0.1.0")
        original = load(fixture.read_bytes())["files"]["package.json"]
        require(exchange(dict(op="edit", contents=original, update=dict(dep=dep, next="1.1.0")))
                == {"Err": "rejected"})
        mark(62)
        launcher(root, Path(directory) / "cargo-peer", writable="Cargo.toml")
        cargo = load((fixture.parents[1] / "edits/mixed.snapshot.json").read_bytes())
        del cargo["files"]["package.json"]
        cargo["releases"] = {k: v for k, v in cargo["releases"].items() if k.startswith("crate:")}
        result = subprocess.run([binary, "check-provider", Path(directory) / "cargo-peer"], input=json.dumps(cargo).encode(),
                                env={}, cwd=directory, capture_output=True, timeout=90, check=True)
        require(not result.stderr)
        cargo_report = load(result.stdout)
        require(cargo_report == dict(schema=1, manifests=1, dependencies=2, groups=1, edits=2,
                                     custom_dependencies=0))
        mark(63)
        module = ("module example.invalid/test\n\nrequire (\n"
                  "\texample.org/widget v1.2.3 // retain\n\texample.org/other v1.0.0\n)\n")
        go = dict(config="{packageRules:[{matchManagers:['gomod'],groupName:'modules'}]}",
                  files={"go.mod": module},
                  releases={"go:example.org/widget": ["v1.2.4"], "go:example.org/other": ["v1.0.1"]})
        result = subprocess.run([binary, "check-provider", peer], input=json.dumps(go).encode(),
                                env={}, cwd=directory, capture_output=True, timeout=90, check=True)
        require(not result.stderr)
        go_report = load(result.stdout)
        require(go_report == dict(schema=1, manifests=1, dependencies=2, groups=1, edits=2,
                                  custom_dependencies=0))
        mark(64)
        go_mixed = check_go_mixed(binary, peer, directory)
        mark(65)
        nuget = check_nuget(binary, peer, directory)
        mark(66)
        ruby_report = check_bundler(binary, peer, directory)
        mark(67)
        pip_peer = Path(directory) / "pip-peer"
        launcher(root, pip_peer, writable="requirements.txt")
        requirements = "# pinned dependencies\nalpha==1.2.3\nwidget==2.0.0\n"
        pip = dict(config='{"groupName":"python"}', files={"requirements.txt": requirements},
                   releases={"pypi:alpha": ["1.2.4"], "pypi:widget": ["2.0.1"]})
        result = subprocess.run([binary, "check-provider", pip_peer], input=json.dumps(pip).encode(),
                                env={}, cwd=directory, capture_output=True, timeout=90, check=True)
        require(not result.stderr)
        pip_report = load(result.stdout)
        require(pip_report == go_report)
        mark(68)
        mixed_peer = Path(directory) / "mixed-pip-peer"
        launcher(root, mixed_peer, writable="requirements.txt", pip_policy=True)
        pip_mixed = check_mixed_pip(binary, mixed_peer, directory)
        mark(69)
        for unsupported in ("-r more.txt", "alpha>=1.0", "alpha==1.2.3 --hash=sha256:00"):
            require(exchange(dict(op="extract", file="requirements.txt", contents=unsupported))
                    == {"Err": "rejected"})
        mark(70)
        mixed_steps = check_mixed_orders(root, binary, directory)
        mark(71)
        dockerfile = check_dockerfile(binary, peer, directory)
        mark(72)
        frontend = check_dockerfile(binary, peer, directory, frontend=True)
        mark(73)
        npm_edits = check_vectors(binary, peer, directory, npm_edit_vectors())
        mark(74)
        mixed = check_mixed_manifests(binary, Path(directory) / "cargo-peer", directory)
        mark(75)
        pages = check_vectors(binary, peer, directory, npm_page_vectors())
        mark(76)
        registry_pages = check_vectors(binary, peer, directory, registry_page_vectors())
        mark(77)
        docker_go = check_vectors(binary, peer, directory, docker_go_vectors())
        mark(80)
        markers = check_two_edits(binary, pip_peer, directory, marker_snapshot(),
                                  marker_snapshot(updated=True), "python", 2)
        mark(81)
        gems = check_two_edits(binary, peer, directory, ruby_group_snapshot(),
                               ruby_group_snapshot(updated=True), "ruby", 3)
        mark(82)
        projects = check_two_edits(binary, peer, directory, ruby_projects_snapshot(),
                                   ruby_projects_snapshot(updated=True), "ruby", 3)
        mark(83)
        assets = check_two_edits(binary, peer, directory, nuget_assets_snapshot(),
                                 nuget_assets_snapshot(updated=True), "dotnet", 3)
        mark(84)
        external = check_two_edits(binary, peer, directory, docker_external_snapshot(),
                                   docker_external_snapshot(updated=True), "images", 4)
        mark(85)
        project = check_two_edits(binary, peer, directory, pep621_snapshot(),
                                  pep621_snapshot(updated=True), "python", 3)
        mark(86)
        aliases = check_two_edits(binary, Path(directory) / "cargo-peer", directory, cargo_alias_snapshot(),
                                  cargo_alias_snapshot(updated=True), "rust", 3)
        mark(87)
        runtime = check_two_edits(binary, peer, directory, bun_runtime_snapshot(),
                                  bun_runtime_snapshot(updated=True), "bun-toolchain", 3)
        mark(88)
        rebound = check_bun_rebound(binary, root, directory)
        mark(89)
        npm_aliases = check_two_edits(binary, peer, directory, npm_alias_snapshot(),
                                      npm_alias_snapshot(updated=True), "aliased", 2)
        tools = []
        for nested in (False, True):
            mark(91 if nested else 90)
            tools.append(check_two_edits(binary, peer, directory, npm_tool_snapshot(nested=nested),
                                         npm_tool_snapshot(nested=nested, updated=True), "toolchain", 2))
        mark(92)
        actions = check_two_edits(binary, peer, directory, actions_snapshot(),
                                  actions_snapshot(updated=True), "actions", 3)
        mark(93)
        gitlab = check_two_edits(binary, peer, directory, gitlab_snapshot(),
                                 gitlab_snapshot(updated=True), "gitlab", 2)
        mark(94)
        hooks = check_two_edits(binary, peer, directory, precommit_snapshot(),
                                precommit_snapshot(updated=True), "hooks", 2)
        mark(95)
        mise = check_two_edits(binary, peer, directory, mise_snapshot(),
                               mise_snapshot(updated=True), "toolchain", 2)
        return dict(report, mise=mise, precommit=hooks, gitlab_include=gitlab,
                    github_actions=actions, npm_tools=tools, npm_alias=npm_aliases, bun_rebound=rebound, bun_runtime=runtime,
                    cargo_alias=aliases, pep621=project, dockerfile_external=external, nuget_assets=assets,
                    bundler_projects=projects, bundler_groups=gems, pip_markers=markers,
                    docker_go_cases=docker_go, boundary_cases=boundaries,
                    registry_page_cases=registry_pages, npm_page_cases=pages,
                    mixed_manifests=mixed, npm_edit_cases=npm_edits, wire_exchanges=wire_exchanges,
                    stale_edits_held=1, metadata_versions=2, cargo=cargo_report,
                    gomod=go_report, gomod_mixed=go_mixed, bundler=ruby_report, nuget=nuget,
                    pip_requirements=pip_report, pip_mixed=pip_mixed, pip_order_steps=mixed_steps,
                    dockerfile=dockerfile, dockerfile_frontend=frontend, rejected_requirements=3)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    stage = 10

    def mark(code):
        nonlocal stage
        stage = code

    try:
        print(json.dumps(run(args.root.resolve(strict=True), args.binary.resolve(strict=True), mark)))
    except (ValueError, OSError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit(stage)


if __name__ == "__main__":
    main()
