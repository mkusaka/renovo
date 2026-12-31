"""Bounded read-only archive identity/metadata witness for exactly PR35 leaf.

Only two known compare-versions tarballs are obtained from the canonical
public npm endpoint. Exact origin/version/SRI and SHA1 URL fragments are
bound to original + historical lock records before any read. Never extract
files, install, run package scripts, execute archive code or follow redirects.
"""
import argparse
import base64
import hashlib
import io
import json
from pathlib import Path
import re
import tarfile
import urllib.request
import urllib.error

from best_practices_oracle import ESLINT, equal
from compare import REVISION, load, require
from original_complete_tree_full_fixture import checked
from public_history_npm import MAJORS
from public_yarn_graph import proposal as historical_pair

PACKAGE='compare-versions'
MAX_COMPRESSED=2*1024*1024
MAX_LOGICAL_TAR=8*1024*1024
PINNED={
    '3.6.0':('1a5689913685e5a87637b8d3ffca75514ec41d62','sha512-W6Af2Iw1z4CB7q4uU4hv646dW9GQuBM+YpC0UvUCWSD8w90SJjp+ujJuXaEMtAXBtSqGfMPuFOVn4/+FlaqfBA=='),
    '6.1.0':('3f2131e3ae93577df111dba133e6db876ffe127a','sha512-LNZQXhqUvqUTotpZ00qLSaify3b4VFD588aRr8MKFw4CMUr98ytzCW5wDH5qx/DEY5kCDXcbcRuCqL0szEf2tg=='),
}

class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self,*args,**kwargs):
        return None


def lock_record(lock, version):
    name=PACKAGE
    start=f'{name}@^{version}:\n'
    require(lock.count(start)==1)
    first=lock[lock.index(start):].split('\n\n',1)[0]
    fragment,sri=PINNED[version]
    resolved=f'https://registry.yarnpkg.com/{name}/-/{name}-{version}.tgz#{fragment}'
    expected=f'{start}  version "{version}"\n  resolved "{resolved}"\n  integrity {sri}'
    equal(first,expected)
    # No incoming dependency edge to this name and no other selector/record.
    equal(sum(name in line for line in lock.splitlines()),2)
    return dict(version=version,resolved=resolved,integrity=sri,sha1=fragment,archive_url=f'https://registry.npmjs.org/{name}/-/{name}-{version}.tgz')


def fetch(record):
    # HTTPS TLS verification uses the platform trust store. No other endpoint
    # or redirect is contacted, and only bounded compressed bytes are read.
    opener=urllib.request.build_opener(NoRedirect())
    req=urllib.request.Request(record['archive_url'],headers={'User-Agent':'renovo-fixed-archive-witness/1','Accept':'application/octet-stream','Accept-Encoding':'identity'},method='GET')
    with opener.open(req,timeout=30) as response:
        equal(response.status,200)
        equal(response.geturl(),record['archive_url'])
        length=response.headers.get('Content-Length')
        if length is not None:require(0<int(length)<=MAX_COMPRESSED)
        raw=response.read(MAX_COMPRESSED+1)
    require(0<len(raw)<=MAX_COMPRESSED)
    equal(hashlib.sha1(raw).hexdigest(),record['sha1'])
    equal('sha512-'+base64.b64encode(hashlib.sha512(raw).digest()).decode(),record['integrity'])
    return raw


def package_metadata(raw,record):
    seen=set();logical=0;metadata=None;count=0
    # Streaming tar reader, no extraction or file writes. Only package.json
    # metadata content is loaded; every other member is skipped safely.
    with tarfile.open(fileobj=io.BytesIO(raw),mode='r|gz') as archive:
        for member in archive:
            count+=1;require(count<=512 and member.name not in seen);seen.add(member.name)
            require((member.name.startswith('package/') or (member.name=='package' and member.isdir())) and all(p not in ('.','..') for p in member.name.split('/')) and (member.isfile()or member.isdir()))
            logical+=member.size;require(logical<=MAX_LOGICAL_TAR)
            if member.name=='package/package.json':
                require(member.isfile()and 0<member.size<=128*1024 and metadata is None)
                reader=archive.extractfile(member);require(reader is not None)
                metadata=load(reader.read(member.size+1));require(isinstance(metadata,dict))
    require(metadata is not None)
    equal([metadata['name'],metadata['version']],[PACKAGE,record['version']])
    dep_fields=('dependencies','optionalDependencies','peerDependencies','bundledDependencies','bundleDependencies')
    dependencies={k:metadata[k] for k in dep_fields if k in metadata}
    leaf=all(not v for v in dependencies.values())
    scripts=metadata.get('scripts',{});require(isinstance(scripts,dict))
    lifecycle=sorted(set(scripts)&{'preinstall','install','postinstall','prepare','prepublish','preprepare','postprepare'})
    return dict(name=metadata['name'],version=metadata['version'],dependency_fields=dependencies,script_names=sorted(scripts),install_lifecycle_script_names=lifecycle,bin_present=bool(metadata.get('bin')),gypfile_present='package/binding.gyp' in seen,tar_entries=count,logical_member_bytes=logical,script_free_leaf=bool(leaf and not lifecycle and 'package/binding.gyp' not in seen))


def capture(tree,public):
    source,_,files=checked(tree,public)[ESLINT];historical=next(c for c in MAJORS if c[0]==35);manifest,lock=historical_pair(files,historical)
    records=[lock_record(files['yarn.lock'],'3.6.0'),lock_record(lock,'6.1.0')]
    evidence=[]
    for record in records:
        raw=fetch(record);metadata=package_metadata(raw,record)
        evidence.append(dict(**record,compressed_bytes=len(raw),archive_sha256=hashlib.sha256(raw).hexdigest(),metadata=metadata,tgz_base64=base64.b64encode(raw).decode()))
    return dict(schema=1,revision=REVISION,package=PACKAGE,source_commit=source['commit'],source_tree=source['tree'],public_historical_pr=historical[0],public_historical_head=historical[1],original_manifest_sha256=hashlib.sha256(files['package.json'].encode()).hexdigest(),original_lock_sha256=hashlib.sha256(files['yarn.lock'].encode()).hexdigest(),historical_manifest_sha256=hashlib.sha256(manifest.encode()).hexdigest(),historical_lock_sha256=hashlib.sha256(lock.encode()).hexdigest(),archives=evidence,archive_sri_verified=True,archive_runtime_executed=False,package_installed=False,actual_release_timestamp_latest_verified=False,source_post_update_complete=False,artifact_complete=False,remote_stage=False)


def main():
    p=argparse.ArgumentParser(description=__doc__)
    for arg in ('tree-json','public-root','output'):p.add_argument('--'+arg,required=True,type=Path)
    a=p.parse_args();r=capture(a.tree_json,a.public_root);a.output.write_text(json.dumps(r,indent=2)+'\n');print(json.dumps(dict(package=PACKAGE,archives=[{k:x[k]for k in ('version','compressed_bytes','archive_sha256','metadata')}for x in r['archives']],archive_sri_verified=True,artifact_complete=False),indent=2))


if __name__=='__main__':main()
