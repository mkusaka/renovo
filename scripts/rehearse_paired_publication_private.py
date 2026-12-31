"""Run the fixed paired publication transcript in a fresh no-route namespace.

The nested Bubblewrap backend avoids requiring the already isolated test
namespace to create a NETLINK_ROUTE socket. No host network fallback exists.
"""
import argparse
import base64
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import rehearsal_namespace
import rehearse_publication as rehearsal

OUTER = """import os,sys
if os.readlink('/proc/self/ns/net') == sys.argv[1]:
    raise SystemExit(1)
os.execv(sys.argv[2],sys.argv[2:])
"""
PRECHECK = """import os,sys
from pathlib import Path
def require(ok):
    if not ok:
        raise SystemExit(1)
require(all(os.readlink('/proc/self/ns/'+name)!=host for name,host in zip(('net','mnt','pid'),sys.argv[1:4],strict=True)))
status=Path('/proc/self/status').read_text()
require(next(line.split(':',1)[1].strip() for line in status.splitlines() if line.startswith('CapEff:')).strip('0')=='')
require(next(line.split(':',1)[1].strip() for line in status.splitlines() if line.startswith('NoNewPrivs:'))=='1')
require([line.split(':',1)[0].strip() for line in Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in line]==['lo'])
routes=Path('/proc/net/route').read_text().splitlines()
require(not routes or (len(routes)==1 and routes[0].split()[0]=='Iface'))
require(all(not Path(path).exists() for path in ('/workspace','/home','/root','/var','/etc')))
os.execv('/usr/bin/python3',['/usr/bin/python3','-I','-B','/exercise.py','--child',*sys.argv[4:]])
"""


def run(binary, fmt):
    binary = rehearsal_namespace.build(binary)
    script = Path(rehearsal.__file__).resolve()
    host = [os.readlink('/proc/self/ns/'+name) for name in ('net','mnt','pid')]
    fixture = (script.parents[1]/'tests/support/npm_graph.json').read_bytes()
    rehearsal.paired_fixture(fixture)
    with tempfile.TemporaryDirectory(prefix="renovo-paired-rehearsal-") as work:
        mock = Path(work)/"exercise.py"
        mock.write_bytes(script.read_bytes())
        mock.chmod(0o555)
        cmd = ['/usr/bin/unshare','-Urn','--','/usr/bin/python3','-I','-c',OUTER,
               host[0],'/usr/bin/bwrap','--unshare-user','--disable-userns','--assert-userns-disabled',
               '--unshare-pid','--unshare-ipc','--unshare-uts','--share-net','--die-with-parent',
               '--new-session','--cap-drop','ALL','--clearenv','--dir','/usr/bin',
               '--ro-bind','/usr/bin/python3','/usr/bin/python3',
               '--ro-bind','/usr/bin/git','/usr/bin/git','--ro-bind','/usr/lib','/usr/lib',
               '--symlink','usr/lib','/lib','--proc','/proc','--dev','/dev','--tmpfs','/tmp',
               '--ro-bind',str(binary),'/renovo','--ro-bind',str(mock),'/exercise.py',
               '--ro-bind',str(mock),'/usr/bin/curl']
        if Path('/usr/lib64').is_dir():
            cmd += ['--ro-bind','/usr/lib64','/usr/lib64','--symlink','usr/lib64','/lib64']
        cmd += ['--remount-ro','/','--chdir','/','/usr/bin/python3','-I','-B','-c',PRECHECK,*host,
                fmt,'--paired-npm',base64.b64encode(fixture).decode()]
        result = subprocess.run(cmd, cwd=work, env={}, stdin=subprocess.DEVNULL,
                                capture_output=True, timeout=90, check=True)
        rehearsal.require(not result.stderr)
        return rehearsal.checked_summary(result.stdout, fmt, paired=True)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    args=parser.parse_args()
    try:
        rehearsal.require(sys.platform=="linux" and os.getuid()!=0)
        for fmt in ("sha1","sha256"):
            print(json.dumps(run(args.binary,fmt)),flush=True)
    except (OSError, ValueError, subprocess.SubprocessError):
        sys.exit("isolated paired publication rehearsal failed")


if __name__=="__main__":
    main()
