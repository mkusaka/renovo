#!/usr/bin/env python3
"""Compare exact finite native PVP widening against the pinned real lookup."""
import argparse
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import subprocess
from compare import REVISION, load, require
from pvp_cabal_reference import cases, capture

BASE='1'*40;NOW=1798761600;FILE='sample.cabal';ROOT='https://hackage.haskell.org/package/'
def wire(v):return json.dumps(v,separators=(',',':'),sort_keys=True,ensure_ascii=False)
def digest(v):return hashlib.sha256(v.encode()).hexdigest()
def seal(q):
 q['metadata']['sha256']=digest(q['metadata']['body']);q['trusted']['metadata_sha256']=q['metadata']['sha256'];q['trusted']['files_sha256']=digest(wire(q['files']))
def request(item):
 q=dict(schema=1,base=BASE,file=FILE,files={FILE:item['manifest'],'README.md':'unchanged\n'},metadata=dict(base=BASE,package='widget',endpoint=ROOT+'widget.json',status=200,body=wire(item['catalog']),observed_at=NOW),trusted=dict(base=BASE,package='widget',observed_at=NOW,now=NOW,max_response_age_seconds=60,minimum_release_age_seconds=0,minimum_release_age_buffer_seconds=0,timestamp_required=False,ignore_deprecated=item['ignore'],range_strategy=item['strategy']))
 seal(q);return q

def invoke(binary,q,allow=True):
 r=subprocess.run([binary,'inspect-hackage-pvp'],input=wire(q).encode(),capture_output=True,env={},timeout=30)
 if not allow:require(r.returncode==1 and not r.stdout and r.stderr==b'renovo: invalid reviewed Hackage PVP metadata\n');return None
 require(r.returncode==0 and not r.stderr);return load(r.stdout)

def replay(binary,items,ref):
 compared=previews=held=rows=0
 for item,source in zip(items,ref['reports'],strict=True):
  q=request(item);current=source[0]['dep'][2]
  supported=len(source)==1 and item['strategy'] in ('auto','widen') and current.startswith(('>=','<')) and '&&' in current and '||' not in current
  if not supported:invoke(binary,q,False);held+=1;continue
  src,=source;r=invoke(binary,q);require(r['package']=='widget' and r['current_value']==current and r['current_version']==src['current'] and r['range_strategy']=='widen' and r['projection_complete'] and not r['artifact_complete'] and not r['executable'] and not r['full_config_supported'])
  require(sorted([[row['version'],row['deprecated'],row['changelog']] for row in r['rows']])==sorted(src['releases']))
  require(all(row['registry_status']==item['catalog'][row['version']] for row in r['rows']))
  expected='empty_catalog' if not item['catalog'] else 'no_satisfying_current' if src['current'] is None else 'reviewed';require(r['outcome']==expected)
  require(sorted([[c['version'],c['new_value'],c['update_type'],False] for c in r['candidates']])==sorted(src['updates']))
  for c in r['candidates']:
   expected=item['manifest'].replace(current,c['new_value']);require(c['manifest']==expected and c['manifest_sha256']==digest(expected));previews+=1
  compared+=1;rows+=len(r['rows'])
 original=request(items[0]);bad=[]
 def change(path,v,reseal=True):
  q=deepcopy(original);obj=q
  for key in path[:-1]:obj=obj[key]
  obj[path[-1]]=v
  if reseal:seal(q)
  bad.append(q)
 for key,val in [('endpoint','https://example.invalid/widget.json'),('status',403),('package','another'),('base','2'*40),('observed_at',NOW+1),('body','{"1.2.3":"normal","1.2.3":"deprecated"}'),('body','{"1.2.3":"unknown"}'),('body','{"01.2.3":"normal"}'),('body','{"1.9007199254740992":"normal"}')]:change(['metadata',key],val)
 for path in ['cabal.project.freeze','cabal.project','stack.yaml.lock','nested/sibling.cabal','../README.md','SAMPLE.cabal','SAMPLE.cabal.']:
  change(['files',path],'x')
 for value in ['-- build-depends: widget >=1.2 && <1.3\n'+original['files'][FILE],original['files'][FILE]+'executable tool\n  build-depends: widget >=1.2 && <1.3\n',original['files'][FILE].replace('widget','1234'),original['files'][FILE].replace('>=1.2 && <1.3','>=1.2 && <1.2'),original['files'][FILE].replace('>=1.2 && <1.3','>=1.2 && <1.3, other >=2.0 && <3.0')]:change(['files',FILE],value)
 change(['trusted','files_sha256'],'0'*64,False);change(['trusted','metadata_sha256'],'0'*64,False)
 for q in bad:invoke(binary,q,False)
 q=deepcopy(original);q['metadata']['observed_at']=NOW-61;q['trusted']['observed_at']=NOW-61;r=invoke(binary,q);require(not r['projection_complete'] and r['outcome']=='stale_observation' and not r['candidates'])
 q=deepcopy(original);q['trusted']['minimum_release_age_seconds']=100;q['trusted']['timestamp_required']=True;r=invoke(binary,q);require(not r['projection_complete'] and r['outcome']=='missing_release_timestamps' and not r['candidates'])
 q['trusted']['timestamp_required']=False;r=invoke(binary,q);require(r['projection_complete'] and r['candidates'] and not r['release_timestamps_available'])
 return dict(native_profiles=compared,release_rows=rows,exact_constraint_previews=previews,intentional_scope_holds=held,negative_controls=len(bad),age_freshness_controls=3,differences=0)

def main():
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('root',type=Path);p.add_argument('--binary',type=Path,required=True);args=p.parse_args();items=list(cases());r=capture(args.root.resolve(),items);expected=load((Path(__file__).resolve().parents[1]/'fixtures/pvp-cabal-source-observations.json').read_bytes());require(r==expected)
 print(json.dumps(dict(revision=REVISION,source_profiles=len(items),source_declarations=sum(map(len,r['reports'])),**replay(args.binary.resolve(),items,r)),sort_keys=True))
if __name__=='__main__':main()
