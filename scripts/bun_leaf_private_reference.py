"""Fixed official Bun 1.5.0 in an independent loopback-only sandbox."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile

from helm_https_mirror_reference import SETUP
from yarn_classic_frozen_reference import RUNTIME_LIBS
from npm_lock_only_private_reference import LIBS, PYTHON_SHA

VERSION = "1.5.0"
ARCHIVE_SIZE = 80756368
ARCHIVE_SHA256 = "ad27ca7de655a39872dbc6827bb41cd1bdc321eeeacb6d84861d28908784f7b6"
ARCHIVE_SHA1 = "7c5d1ed977c9be1d01fb2bd95dd82b0fc4747721"
ARCHIVE_SHA512 = "D42dKQKqEJGGJ7ECSHkF8BV2M/nTP6ZJPr1p1ph3LHo79R4WPicLRDewd9O7yLRnExExNmr033YebWE8INHAPg=="
BUN_SHA256 = "323303f7f3d43ff465f76d452a6a3a4a95c1493f76a4441b3f819f9a4e197f63"
MEMBERS = {"package/bin/bun":159201928,"package/package.json":415,"package/README.md":99}
PRECHECK = r"""
import errno,os,sys
from pathlib import Path
assert all(os.readlink('/proc/self/ns/'+name)!=host for name,host in zip(('net','mnt','pid'),sys.argv[1:4],strict=True))
status=Path('/proc/self/status').read_text()
assert next(line.split(':',1)[1].strip() for line in status.splitlines() if line.startswith('CapEff:')).strip('0')==''
assert next(line.split(':',1)[1].strip() for line in status.splitlines() if line.startswith('NoNewPrivs:'))=='1'
interfaces=[line.split(':',1)[0].strip() for line in Path('/proc/net/dev').read_text().splitlines()[2:] if ':' in line]
assert interfaces==['lo'] and len(Path('/proc/net/route').read_text().splitlines())==1
assert all(not Path(path).exists() for path in ('/workspace','/home','/root','/var','/etc'))
assert not list(Path('/python/lib/python3.12/site-packages').iterdir())
for path in ('/runtime/bun','/python/bin/python3.12','/scripts/bun_leaf_runtime.py','/native/renovo','/usr/bin/git'):
    try:
        fd=os.open(path,os.O_RDWR); os.close(fd); raise AssertionError('writable trusted mount')
    except OSError as error:
        assert error.errno in (errno.EROFS,errno.EACCES,errno.EPERM,errno.ETXTBSY)
assert sys.argv[4] in ('typed','source')
argv=['/python/bin/python3.12','-B','/scripts/bun_leaf_runtime.py','--binary','/native/renovo']
if sys.argv[4]=='typed':
    argv.append('--typed')
os.execv(argv[0],argv)
"""


def digest(path):
    with path.open("rb") as handle:
        return hashlib.file_digest(handle,"sha256").hexdigest()


def verify_tool(archive, bun):
    assert archive.stat().st_size == ARCHIVE_SIZE
    sha256,sha1,sha512=hashlib.sha256(),hashlib.sha1(),hashlib.sha512()
    with archive.open("rb") as file:
        while chunk:=file.read(1024*1024):
            sha256.update(chunk);sha1.update(chunk);sha512.update(chunk)
    assert sha256.hexdigest()==ARCHIVE_SHA256 and sha1.hexdigest()==ARCHIVE_SHA1
    assert base64.b64encode(sha512.digest()).decode()==ARCHIVE_SHA512
    with tarfile.open(archive,"r:gz") as contents:
        rows=contents.getmembers()
        assert len(rows)==len(MEMBERS) and {r.name:r.size for r in rows}==MEMBERS
        assert all(r.isfile() and not r.linkname for r in rows)
        metadata=json.load(contents.extractfile("package/package.json"))
        assert metadata["name"]=="@oven/bun-linux-x64" and metadata["version"]==VERSION
        assert metadata.get("os")==["linux"] and metadata.get("cpu")==["x64"] and not metadata.get("scripts")
        with contents.extractfile("package/bin/bun") as handle:
            assert hashlib.file_digest(handle,"sha256").hexdigest()==BUN_SHA256
    assert bun.stat().st_size==MEMBERS["package/bin/bun"] and digest(bun)==BUN_SHA256


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive",type=Path,required=True)
    parser.add_argument("--bun",type=Path,required=True)
    parser.add_argument("--python",type=Path,required=True)
    parser.add_argument("--binary",type=Path,required=True)
    parser.add_argument("--typed",action="store_true",help="also replay actual solver receipts through typed repository lifecycle")
    parser.add_argument("--capture",type=Path)
    parser.add_argument("--check-source",type=Path,help="check exact frozen raw source pairs; native result is a separate gate")
    args=parser.parse_args()
    archive,bun,python,binary=(getattr(args,key).resolve(strict=True) for key in ("archive","bun","python","binary"))
    verify_tool(archive,bun)
    assert digest(python)==PYTHON_SHA
    stdlib=python.parent.parent/"lib/python3.12"
    assert (stdlib/"os.py").is_file()
    scripts=Path(__file__).resolve().parent
    host=[os.readlink(f"/proc/self/ns/{name}") for name in ("net","mnt","pid")]
    with tempfile.TemporaryDirectory(prefix="renovo-bun-private-runner-") as tmp:
        empty=Path(tmp)/"empty"
        empty.mkdir()
        cmd=["/usr/bin/unshare","-Urn","--","/usr/bin/python3","-I","-c",SETUP,host[0],
             "/usr/bin/bwrap","--unshare-user","--disable-userns","--assert-userns-disabled",
             "--unshare-pid","--unshare-ipc","--unshare-uts","--unshare-cgroup-try","--share-net",
             "--die-with-parent","--new-session","--cap-drop","ALL","--clearenv","--proc","/proc",
             "--dev","/dev","--tmpfs","/tmp","--ro-bind",str(bun),"/runtime/bun",
             "--ro-bind",str(python),"/python/bin/python3.12",
             "--ro-bind",str(stdlib),"/python/lib/python3.12",
             "--ro-bind",str(empty),"/python/lib/python3.12/site-packages",
             "--ro-bind",str(binary),"/native/renovo","--ro-bind","/usr/bin/git","/usr/bin/git",
             "--ro-bind","/usr/bin/env","/usr/bin/env"]
        # The shared mirror fixture helpers are source only, no npm runtime.
        for script in ("bun_leaf_runtime.py","npm_lock_only_artifacts.py","compare.py","upstream.py"):
            cmd.extend(("--ro-bind",str(scripts/script),"/scripts/"+script))
        for library in RUNTIME_LIBS+LIBS:
            cmd.extend(("--ro-bind",library,library))
        for key,value in {"PATH":"/runtime:/usr/bin:/bin","TMPDIR":"/tmp",
                          "PYTHONNOUSERSITE":"1","PYTHONDONTWRITEBYTECODE":"1"}.items():
            cmd.extend(("--setenv",key,value))
        cmd.extend(("--remount-ro","/","--chdir","/tmp","/python/bin/python3.12","-B","-S","-c",PRECHECK,*host,"typed" if args.typed else "source"))
        result=subprocess.run(cmd,cwd=tmp,env={},input=b"",capture_output=True,timeout=180)
        if result.returncode:
            raise RuntimeError(("isolated Bun",result.stderr.decode(errors="replace")[:6000]))
        assert not result.stderr
        report=json.loads(result.stdout)
        report.update(dict(private_network_mount_pid_preflight=True,source_archive_sha256=ARCHIVE_SHA256,
                           bun_sha256=BUN_SHA256,python_sha256=PYTHON_SHA,native_binary_sha256=digest(binary)))
        if args.check_source:
            expected=json.loads(args.check_source.read_bytes())
            for key in ("paired","maintenance","source_archive_sha256","bun_sha256","python_sha256",
                        "private_network_mount_pid_preflight","install_scripts","package_builds","installed_packages"):
                assert report[key]==expected[key],key
            assert sorted(report["requests"])==sorted(expected["requests"])
        raw=json.dumps(report,sort_keys=True,indent=2)+"\n"
        if args.capture:
            with args.capture.open("x",encoding="utf-8") as f:
                f.write(raw)
        print(json.dumps({key:value for key,value in report.items() if key not in ("paired","maintenance","native")},
                         sort_keys=True))
        print(json.dumps(dict(paired={k:v for k,v in report["paired"].items() if k not in ("before","after","old_manifest","new_manifest")},
                              maintenance={k:v for k,v in report["maintenance"].items() if k not in ("manifest","before","after")},
                              native={k:v for k,v in report["native"].items() if k!="request"}),sort_keys=True))


if __name__=="__main__":
    main()
