#!/usr/bin/env python3
"""Finite Rust toolchain source/native parity and conservative trust controls."""
import argparse
import copy
from datetime import datetime
import hashlib
import json
from pathlib import Path
import subprocess
from compare import REVISION,load,require
from rust_toolchain_release_reference import BODY,ENDPOINT,REGISTRY,cases,capture,validate
BASE='4'*40
NOW=1798711200

def packed(v):return json.dumps(v,sort_keys=True,separators=(',',':'),ensure_ascii=False)
def sha(v):return hashlib.sha256(v.encode() if isinstance(v,str) else v).hexdigest()
def seal(r):
 o=r['observation'];o['sha256']=sha(o['body']);r['trusted']['observation_sha256']=sha(packed([o[k] for k in ('base','package','endpoint','status','observed_at','sha256')]))
 r['trusted']['files_sha256']=sha(packed(r['files']));return r

def request(c):
 return seal(dict(schema=1,base=BASE,file=c['file'],files={c['file']:c['manifest'],'README.md':'inert\n'},observation=dict(base=BASE,package='rust',endpoint=ENDPOINT,status=200,observed_at=NOW-50,body=BODY),trusted=dict(base=BASE,package='rust',now=NOW,max_response_age_seconds=50,minimum_release_age_seconds=0,minimum_release_age_buffer_seconds=0,range_strategy=c['strategy'],ignore_unstable=c['ignore'])))

def invoke(binary,r,ok=True):
 p=subprocess.run([binary,'inspect-rust-toolchain-channel'],env={},input=packed(r).encode(),capture_output=True,timeout=30)
 if not ok:require(p.returncode==1 and not p.stdout and p.stderr==b'renovo: invalid reviewed Rust toolchain channel metadata\n');return None
 require(p.returncode==0 and not p.stderr);return load(p.stdout)

def time(raw):return int(datetime.fromisoformat(raw.replace('Z','+00:00')).timestamp())
def native(binary,source):
 source_rows={v:time(d) for v,d in source['observed']['releases']};passed=held=edits=hosts=0
 for c,s in zip(cases(),source['profiles']):
  req=request(c)
  if s['lookup'] is None:invoke(binary,req,False);held+=1;continue
  out=invoke(binary,req);dep=s['extracted']['dep'];lookup=s['lookup'];scope=s['extracted']['scope']
  require([out['dep_name'],out['datasource'],out['dep_type'],out['current_value']]==dep[:4])
  require(out['lookup_current']==lookup['current'] and out['range_strategy']==lookup['range'] and out['skip_reason']==lookup['skip'])
  require(out['constraint']==scope['constraints']['rust']['value'] and out['precedence']==scope['precedence'])
  require(out['declared_release_present']==(dep[3] in source_rows) and out['lookup_current_present']==(lookup['current'] in source_rows) and out['response_fresh'])
  host=c['name'].startswith('host-');require(out['host_specific_hold']==host and out['projection_complete']==(not host));hosts+=int(host)
  require(out['endpoint']==ENDPOINT and out['cache_key']==REGISTRY and out['source_url']==source['observed']['sourceUrl'] and out['duplicate_manifest_rows']==2 and out['ignored_dated_channels']==2)
  require(out['files_sha256']==req['trusted']['files_sha256'] and out['observation_sha256']==req['trusted']['observation_sha256'] and out['response_sha256']==req['observation']['sha256'])
  require(not any(out[k] for k in ('full_config_supported','artifact_complete','executable')))
  require({r['version']:r['published_at'] for r in out['rows']}==source_rows)
  actual=[[r['selected_version'],r['new_value'],r['update_type'],False,r['manifest']] for r in out['candidates']]
  require(actual==lookup['updates'])
  require(all(r['published_at']==source_rows[r['selected_version']] and r['manifest_sha256']==sha(r['manifest']) and r['value_is_exact_target']==(r['selected_version']==r['new_value']) for r in out['candidates']))
  edits+=len(actual);passed+=1
 base=request(list(cases())[0]);negatives=[]
 def neg(fn,refresh=True):
  x=copy.deepcopy(base);fn(x);negatives.append(seal(x) if refresh else x)
 for path in ('rust-toolchain','nested/rust-toolchain.toml','Rust-Toolchain.toml','README.MD','.rustup/settings.toml'):
  neg(lambda x,path=path:x['files'].update({path:'inert'}))
 for text in ('[toolchain]\npath="./local"\n','[toolchain]\nchannel="1.82.0"\npath="./local"\n','[toolchain]\nchannel="1.82.0"\nunknown=true\n','[toolchain]\nchannel="1.82.0"\nchannel="1.84.0"\n','[toolchain]\nchannel="nightly-2025-02-30"\n','[toolchain]\nchannel="1.82.0-rc.1"\n','[toolchain]\nchannel="1.82.0"\nprofile="unknown"\n'):
  neg(lambda x,text=text:x['files'].update({'rust-toolchain.toml':text}))
 for url in ('https://wrong.invalid/dist/2025-11-25/channel-rust-1.84.0.toml','static.rust-lang.org/dist/2025-02-30/channel-rust-nightly.toml','static.rust-lang.org/dist/2025-11-25/channel-rust-abc.toml','static.rust-lang.org/dist/2025-11-25/channel-rust-1.84.0-x86_64-unknown-linux-gnu.toml','static.rust-lang.org/dist/2025-11-25/channel-rust-1.84.toml'):
  neg(lambda x,url=url:x['observation'].update(body=BODY+url+'\n'))
 for fields in ({'base':'3'*40},{'package':'other'},{'endpoint':ENDPOINT+'?q=rust'},{'status':302},{'observed_at':NOW+1}):neg(lambda x,fields=fields:x['observation'].update(fields))
 neg(lambda x:x['trusted'].update(range_strategy='bump'));neg(lambda x:x['trusted'].update(minimum_release_age_seconds=2**64-1,minimum_release_age_buffer_seconds=1))
 neg(lambda x:x['trusted'].update(observation_sha256='0'*64),False);neg(lambda x:x['files'].update({'README.md':'changed'}),False);neg(lambda x:x['observation'].update(body='tampered'),False)
 for r in negatives:invoke(binary,r,False)
 stale=copy.deepcopy(base);stale['trusted']['max_response_age_seconds']=49;out=invoke(binary,stale);require(not out['response_fresh'] and not out['projection_complete'] and not out['candidates'] and all(r['status']=='stale_observation' for r in out['rows']))
 age=copy.deepcopy(base);age['trusted']['minimum_release_age_seconds']=NOW-source_rows['2.0.0'];require(any(r['selected_version']=='2.0.0' for r in invoke(binary,age)['candidates']));age['trusted']['minimum_release_age_seconds']+=1;out=invoke(binary,age);require(not out['projection_complete'] and all(r['selected_version']!='2.0.0' for r in out['candidates']) and any(r['status']=='release_too_young' for r in out['rows']))
 reorder=copy.deepcopy(base);reorder['observation']['body']=BODY.replace('2024-10-19/channel-rust-1.82.0.toml\nstatic.rust-lang.org/dist/2024-10-18/channel-rust-1.82.0.toml','2024-10-18/channel-rust-1.82.0.toml\nstatic.rust-lang.org/dist/2024-10-19/channel-rust-1.82.0.toml');seal(reorder);out=invoke(binary,reorder);require(next(r['published_at'] for r in out['rows'] if r['version']=='1.82.0')==time('2024-10-19T00:00:00Z') and out['observation_sha256']!=base['trusted']['observation_sha256'])
 future=copy.deepcopy(base);future['observation']['body']=BODY+'static.rust-lang.org/dist/2099-01-01/channel-rust-3.0.0.toml\n';seal(future);out=invoke(binary,future);require(not out['projection_complete'] and any(r['version']=='3.0.0' and r['status']=='future_release' for r in out['rows']) and all(r['selected_version']!='3.0.0' for r in out['candidates']))
 return dict(native_profiles=passed,source_extraction_holds=held,host_specific_holds=hosts,native_exact_previews=edits,negative_controls=len(negatives),age_freshness_order_controls=5)

def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('--binary',type=Path,required=True);a=p.parse_args()
 try:
  x=capture(a.root.resolve(strict=True));validate(x);fixed=Path(__file__).resolve().parents[1]/'fixtures/rust-toolchain-release-source.reference.json';require(sha(fixed.read_bytes())=='6c7905b3e219cc5140f71746163d4cb7acd60ecbab56a65fe9ef7cf4ed910dcc' and (packed(x)+'\n').encode()==fixed.read_bytes());print(packed(dict(revision=REVISION,source_profiles=24,source_release_rows=11,source_updates=25,source_channel_controls=18,**native(a.binary.resolve(strict=True),x))))
 except (OSError,ValueError,KeyError,TypeError,subprocess.SubprocessError):p.exit(1,'Fixed Rust toolchain source/native comparison failed\n')
if __name__=='__main__':main()
