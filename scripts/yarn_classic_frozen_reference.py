"""Fixed Yarn Classic frozen fixture replay; no live registry or lifecycle.

The downloaded official tool archive is supplied explicitly, verified before
extraction, and run directly in an isolated user/network namespace. The only
package artifacts available to the tool are checked-in, inert fixture tgz
receipts. A frozen acceptance is not evidence of a general Yarn solver.
"""
import argparse
import base64
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tarfile
import tempfile
from urllib.parse import urlsplit

from compare import load, require
from groups_oracle import verify
import yarn_dedupe_oracle as oracle

VERSION = "1.22.22"
SIZE = 1238429
EXPANDED = 5340487
SHA256 = "c17d3797fb9a9115bf375e31bfd30058cac6bc9c3b8807a3d8cb2094794b51ca"
SHA1 = "ac34549e6aa8e7ead463a7407e1c7390f61a6610"
INTEGRITY = ("sha512-prL3kGtyG7o9Z9Sv8IPfBNrWTDmXB4Qbes8A9rEzt6wkJV8mUvoirjU0Mp3GGAU06Y0XQyA3/2/RQFVuK7MTfg==")
MEMBERS = {
    "package/LICENSE": (1355, "ae09761b5d27e237571245437653b483bbb85de3cc64b802e8ef47d03aabec1e"),
    "package/bin/yarn": (1025, "9207642def40f4e6a8ebf027d89a2fbc4e874db2c1bd1b85f097bf49ab40fae6"),
    "package/bin/yarnpkg": (42, "b0761f6de0fe5517f021f9ca1aeabd7db8c5bac9fdfdbf91affa8be0729f4fcb"),
    "package/bin/yarn.cmd": (34, "f7c7edcdd3e8e97707ad6dfc2e8f21a8ccd2ed7e96b3f64e31d9c88a7b32e3ff"),
    "package/bin/yarnpkg.cmd": (30, "a6197aae45c4501a3d6a48d813b5fffdacc3fa52cef6b52f1d2c9cb37a120011"),
    "package/lib/cli.js": (5320747, "443ed69e76443b89afddccfc9faec1ff16eb5e500979cc079c696dec4c3d94ee"),
    "package/preinstall.js": (2342, "4641ced6ee6ee791b97e2f80b0298f5194ab757e1c4a9abb5c359b37d67f922b"),
    "package/lib/v8-compile-cache.js": (9910, "ec1d7229ff64232637f255f2f042daf9aeb59b3dd3c66db64e2c2b75cb4562d6"),
    "package/bin/yarn.js": (1015, "148e19db309ec9eaf7720b28df811337906eea8a1758deaa54afee60a6305e04"),
    "package/package.json": (634, "9533b84eaaeea708ab99bcf92772bc81c7389f90a04f8b0188c163f9b3b621c3"),
    "package/README.md": (3353, "20d87dd37f90fcc119246142907fc9014bd8850bf43298499ad1b3f6faed687b"),
}
MAX_PACKAGE = 4096
RUNTIME_LIBS = (
    "/lib/x86_64-linux-gnu/libdl.so.2",
    "/lib/x86_64-linux-gnu/libstdc++.so.6",
    "/lib/x86_64-linux-gnu/libm.so.6",
    "/lib/x86_64-linux-gnu/libgcc_s.so.1",
    "/lib/x86_64-linux-gnu/libpthread.so.0",
    "/lib/x86_64-linux-gnu/libc.so.6",
    "/lib64/ld-linux-x86-64.so.2",
)
ISOLATION_PROBE = r"""
const fs = require('node:fs');
const check = (ok) => { if (!ok) throw new Error('isolation check failed'); };
check(process.version === 'v24.22.3');
for (const p of ['/workspace','/home','/etc','/root','/var']) check(!fs.existsSync(p));
const allowed = ['PATH','HOME','XDG_CACHE_HOME','XDG_CONFIG_HOME','XDG_DATA_HOME',
                  'YARN_IGNORE_PATH','NODE_DISABLE_COMPILE_CACHE','DISABLE_V8_COMPILE_CACHE',
                  'CI','TMPDIR','PWD'];
check(Object.keys(process.env).every(key => allowed.includes(key)));
check(process.env.HOME === '/fixture/home' && process.env.PATH === '/runtime');
const status = fs.readFileSync('/proc/self/status','utf8');
check(/^CapEff:\s*0+$/m.test(status) && /^NoNewPrivs:\s*1$/m.test(status));
const interfaces = fs.readFileSync('/proc/net/dev','utf8').split('\n').slice(2)
  .filter(Boolean).map(line => line.split(':')[0].trim());
check(interfaces.length === 1 && interfaces[0] === 'lo');
const route = fs.readFileSync('/proc/net/route','utf8').trim().split('\n').filter(Boolean);
check(route.length <= 1);
for (const p of ['/tool/package.json','/runtime/node','/lib64/ld-linux-x86-64.so.2']) {
  try { const fd = fs.openSync(p, 'r+'); fs.closeSync(fd); check(false); }
  catch(error) { check(['EROFS','EACCES','EPERM','ETXTBSY'].includes(error.code)); }
}
const marker = '/fixture/isolation-probe';
fs.writeFileSync(marker, 'private', {flag:'wx'}); fs.unlinkSync(marker);
console.log(JSON.stringify(Object.fromEntries(['net','mnt','pid'].map(name =>
  [name,fs.readlinkSync('/proc/self/ns/' + name)]))));
"""



def sha256(blob):
    return hashlib.sha256(blob).hexdigest()


def sri(blob):
    return "sha512-" + base64.b64encode(hashlib.sha512(blob).digest()).decode()


def sha1(blob):
    return hashlib.sha1(blob, usedforsecurity=False).hexdigest()


def unpack_tool(archive, tool):
    require(archive.is_file() and not archive.is_symlink())
    with archive.open("rb") as handle:
        blob = handle.read(SIZE + 1)
    require(len(blob) == SIZE and sha256(blob) == SHA256 and sha1(blob) == SHA1
            and sri(blob) == INTEGRITY)
    tool.mkdir()
    seen = set()
    total = 0
    with tarfile.open(fileobj=io.BytesIO(blob), mode="r|gz") as tar:
        for entry in tar:
            name = entry.name
            # Exact fixed names only: no arbitrary extraction paths or links.
            require(name in MEMBERS and name not in seen and entry.isreg()
                    and not entry.sparse and entry.size == MEMBERS[name][0])
            seen.add(name)
            total += entry.size
            require(total <= EXPANDED and len(seen) <= len(MEMBERS))
            handle = tar.extractfile(entry)
            require(handle is not None)
            payload = handle.read(entry.size + 1)
            require(len(payload) == entry.size and sha256(payload) == MEMBERS[name][1])
            dst = tool.joinpath(*name.split("/")[1:])
            dst.parent.mkdir(parents=True, exist_ok=True)
            with dst.open("xb") as out:
                out.write(payload)
    require(seen == set(MEMBERS) and total == EXPANDED)
    meta = load((tool / "package.json").read_bytes())
    require(meta["name"] == "yarn" and meta["version"] == VERSION
            and meta["bin"] == {"yarn":"./bin/yarn.js", "yarnpkg":"./bin/yarn.js"}
            and not any(meta.get(key) for key in ("dependencies","optionalDependencies","peerDependencies"))
            and set(meta["scripts"]) == {"preinstall"})
    return tool / "bin/yarn.js"


def package_name(value):
    require(re.fullmatch(r"(?:@[a-z0-9][a-z0-9._-]*/)?[a-z0-9][a-z0-9._-]*", value))
    return value


def fixture_receipts(records):
    result = {}
    for row in records:
        name, version = package_name(row["package"]), row["version"]
        require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version))
        require((name, version) not in result and row["script_free"] is True
                and row["optional_free"] is True and row["peer_free"] is True)
        blob = base64.b64decode(row["tgz_base64"],validate=True)
        require(0 < len(blob) <= MAX_PACKAGE and sri(blob) == row["integrity"])
        parsed = urlsplit(row["resolved"])
        basename = f"{name.rsplit('/',1)[-1]}-{version}.tgz"
        require(parsed.scheme == "https" and parsed.netloc == "registry.yarnpkg.com"
                and parsed.path == f"/{name}/-/{basename}" and not parsed.query
                and parsed.fragment == sha1(blob))
        offline = f"{name.split('/')[0]}-{basename}" if name.startswith("@") else basename
        expected = {"name": name, "version":version}
        if row["dependencies"]:
            expected["dependencies"] = row["dependencies"]
        with tarfile.open(fileobj=io.BytesIO(blob), mode="r|gz") as tar:
            entry = tar.next()
            require(entry.name == "package/package.json" and entry.isreg()
                    and not entry.sparse and 0 < entry.size <= MAX_PACKAGE)
            handle = tar.extractfile(entry)
            require(handle is not None)
            raw = handle.read(entry.size+1)
            require(len(raw) == entry.size and load(raw) == expected and tar.next() is None)
        require(all(previous[0] != offline for previous in result.values()))
        result[name,version] = (offline, blob, expected)
    return result


def selectors(lock, receipts):
    """Parse only the exact generated inert subset, not arbitrary Yarn locks."""
    require(lock.startswith(oracle.HEADER))
    targets = {}
    for block in lock[len(oracle.HEADER):].strip("\n").split("\n\n"):
        keys, *lines = block.splitlines()
        require(keys.endswith(":") and len(lines) >= 3)
        version = json.loads(lines[0].removeprefix("  version "))
        require(lines[0].startswith("  version "))
        resolved = json.loads(lines[1].removeprefix("  resolved "))
        integrity = lines[2].removeprefix("  integrity ")
        require(lines[1].startswith("  resolved ") and lines[2].startswith("  integrity "))
        seen_name = None
        fields = {}
        if lines[3:]:
            require(lines[3] == "  dependencies:")
            for line in lines[4:]:
                row = re.fullmatch(r'    ("[^"]+"|[^" ]+) ("[^"]+")',line)
                require(row is not None)
                name = package_name(json.loads(row[1]) if row[1].startswith('"') else row[1])
                require(name not in fields)
                fields[name] = json.loads(row[2])
        for key in keys[:-1].split(", "):
            key = json.loads(key) if key.startswith('"') else key
            name, pin = key.rsplit("@", 1)
            package_name(name)
            require(seen_name in (None,name) and (name,pin) not in targets)
            seen_name = name
            offline, blob, meta = receipts[name,version]
            del offline
            require(resolve_url(name,version,blob) == resolved and sri(blob) == integrity
                    and fields == meta.get("dependencies",{}))
            targets[name,pin] = version
    return targets


def resolve_url(name, version, blob):
    return f"https://registry.yarnpkg.com/{name}/-/{name.rsplit('/',1)[-1]}-{version}.tgz#{sha1(blob)}"


def fixture_expected(manifest, targets, receipts):
    expected = set()
    todo = list(load(manifest.encode())["dependencies"].items())
    edges = set()
    while todo:
        name, pin = todo.pop()
        version = targets[name,pin]
        identity = (name,version)
        if identity in expected:
            continue
        expected.add(identity)
        meta = receipts[identity][2]
        for child, spec in meta.get("dependencies",{}).items():
            edges.add((identity,(child,targets[child,spec])))
            todo.append((child,spec))
    return expected, edges


def verify_install(project, manifest, targets, receipts):
    root = project / "node_modules"
    require(root.is_dir() and not root.is_symlink())
    expected, edges = fixture_expected(manifest,targets,receipts)
    installations = {}
    for entry in root.rglob("*"):
        require(not entry.is_symlink())
        if entry.name == "package.json":
            row = load(entry.read_bytes())
            name = package_name(row["name"])
            version = row["version"]
            identity = (name,version)
            require(identity in receipts and row == receipts[identity][2])
            tail=("node_modules",*name.split("/"))
            require(entry.parent.relative_to(project).parts[-len(tail):] == tail)
            installations[entry.parent] = identity
        elif entry.is_file():
            # Inert fixture archives carry no payload other than package.json.
            require(entry.parent == root and entry.name == ".yarn-integrity")
        else:
            require(entry.is_dir())
    require(set(installations.values()) == expected)

    def resolve(parent, name, pin):
        while True:
            candidate = parent / "node_modules" / name
            if candidate in installations:
                require(installations[candidate] == (name,targets[name,pin]))
                return candidate
            require(parent != project and project in parent.parents)
            parent = parent.parent

    observed_edges = set()
    reached = set()
    todo = [resolve(project,name,pin) for name,pin in load(manifest.encode())["dependencies"].items()]
    while todo:
        path = todo.pop()
        if path in reached:
            continue
        reached.add(path)
        identity = installations[path]
        for name,pin in receipts[identity][2].get("dependencies",{}).items():
            child = resolve(path,name,pin)
            observed_edges.add((identity,installations[child]))
            todo.append(child)
    require(reached == set(installations) and observed_edges == edges)
    return {"versions":len(expected), "installed_copies":len(installations), "edges":len(edges)}


def sandbox(node, tool, base):
    # Yarn Classic internally uses process.binding(), which modern Node's
    # permission mode refuses. Use real kernel isolation instead: no host
    # tree, shell, registry, credentials, or writable system/tool mounts.
    command = ["/usr/bin/unshare","-Urn","--","/usr/bin/bwrap","--unshare-user",
               "--disable-userns","--assert-userns-disabled","--unshare-pid",
               "--unshare-ipc","--unshare-uts","--unshare-cgroup-try","--share-net",
               "--die-with-parent","--new-session","--cap-drop","ALL","--clearenv",
               "--proc","/proc","--dev","/dev","--tmpfs","/tmp",
               "--ro-bind",str(node),"/runtime/node","--ro-bind",str(tool),"/tool",
               "--bind",str(base),"/fixture"]
    for library in RUNTIME_LIBS:
        command.extend(("--ro-bind",library,library))
    environment = {"PATH":"/runtime", "HOME":"/fixture/home",
                   "XDG_CACHE_HOME":"/fixture/cache","XDG_CONFIG_HOME":"/fixture/home",
                   "XDG_DATA_HOME":"/fixture/home","YARN_IGNORE_PATH":"1",
                   "NODE_DISABLE_COMPILE_CACHE":"1","DISABLE_V8_COMPILE_CACHE":"1",
                   "CI":"1","TMPDIR":"/tmp"}
    for key,value in environment.items():
        command.extend(("--setenv",key,value))
    command.extend(("--remount-ro","/","--chdir","/fixture/project","/runtime/node"))
    probe = subprocess.run(command+["-e",ISOLATION_PROBE],cwd=base,env={},input=b"",
                           capture_output=True,timeout=10)
    if probe.returncode:
        raise AssertionError(("isolation preflight",probe.stdout.decode(errors="replace"),
                              probe.stderr.decode(errors="replace")))
    observed=load(probe.stdout)
    require(set(observed)=={"net","mnt","pid"} and all(
        observed[key] != os.readlink(f"/proc/self/ns/{key}") for key in observed))
    return command


def run_install(node, tool, cli, base, state, records, *, negative=None):
    base.mkdir()
    project = base / "project"
    home = base / "home"
    cache = base / "cache"
    mirror = base / "mirror"
    for directory in (project,home,cache,mirror):
        directory.mkdir()
    manifest, lock = state["manifest"], state["lock"]
    receipts = fixture_receipts(records)
    targets = selectors(lock,receipts)
    (project/"package.json").write_bytes(manifest.encode())
    (project/"yarn.lock").write_bytes(lock.encode())
    config = base/"fixture.yarnrc"
    config.write_text('yarn-offline-mirror "/fixture/mirror"\nyarn-offline-mirror-pruning false\n')
    active = fixture_expected(manifest,targets,receipts)[0]
    first = min(active)
    for identity,(filename,blob,_) in receipts.items():
        if identity == first and negative == "missing":
            continue
        if identity == first and negative == "corrupt":
            # Different valid inert gzip, deliberately mismatched by receipt.
            other = next(other for key,(_,other,_) in receipts.items() if key != identity)
            require(other != blob)
            blob=other
        with (mirror/filename).open("xb") as out:
            out.write(blob)
    mirror_before = {p.name: sha256(p.read_bytes()) for p in mirror.iterdir()}
    require(cli == tool/"bin/yarn.js")
    command = sandbox(node,tool,base) + [
        "/tool/bin/yarn.js","install","--offline","--frozen-lockfile",
        "--ignore-scripts","--non-interactive","--no-progress","--no-bin-links",
        "--no-default-rc","--use-yarnrc","/fixture/fixture.yarnrc",
        "--cache-folder","/fixture/cache","--global-folder","/fixture/home/global"]
    result = subprocess.run(command,cwd=project,env={},input=b"",capture_output=True,timeout=20)
    same_project = ((project/"package.json").read_bytes() == manifest.encode()
                    and (project/"yarn.lock").read_bytes() == lock.encode())
    mirror_after = {p.name:sha256(p.read_bytes()) for p in mirror.iterdir()}
    if negative:
        diagnostic = (result.stdout + result.stderr).decode(errors="replace")
        if not same_project or result.returncode == 0:
            raise AssertionError((negative,"project bytes or status",same_project,diagnostic))
        if negative == "missing":
            require("offline mode" in diagnostic and mirror_after == mirror_before)
        else:
            # Yarn Classic may evict the invalid mirror entry, then report
            # that the expected package may not be fetched in offline mode.
            # Only that receipt may be removed; a generic other error is not
            # sufficient evidence of integrity rejection.
            filename,correct,_=receipts[first]
            evicted={name:digest for name,digest in mirror_before.items() if name != filename}
            invalid=("integrity" in diagnostic.lower() or "incorrect" in diagnostic.lower())
            offline=("offline mode" in diagnostic and
                     resolve_url(*first,correct).split("#")[0] in diagnostic)
            require((invalid and mirror_after in (mirror_before,evicted)) or
                    (offline and mirror_after == evicted))
        return {"rejected":negative,"mirror_evicted":len(mirror_before)-len(mirror_after)}
    require(same_project and mirror_after == mirror_before)
    if result.returncode:
        raise AssertionError((result.returncode, result.stdout.decode(errors="replace"),
                              result.stderr.decode(errors="replace")))
    return verify_install(project,manifest,targets,receipts)



def reviewed_local(binary, root, case, fmt):
    """Four disjoint local transitions, never a real repository or remote."""
    root.mkdir()
    before,after=case["input"],case["expected"]
    env={"PATH":"/usr/bin:/bin","HOME":str(root),"GIT_CONFIG_NOSYSTEM":"1",
         "GIT_CONFIG_GLOBAL":"/dev/null","GIT_AUTHOR_NAME":"Fixture",
         "GIT_AUTHOR_EMAIL":"fixture@example.invalid","GIT_COMMITTER_NAME":"Fixture",
         "GIT_COMMITTER_EMAIL":"fixture@example.invalid"}

    def git(*args):
        return subprocess.run(["/usr/bin/git","-c","core.hooksPath=/dev/null",*args],
                              cwd=root,env=env,input=b"",capture_output=True,
                              timeout=10,check=True).stdout

    def native(*args,receipt=None,held=False):
        p=subprocess.run([binary,*args],cwd=root,env=env,
                         input=b"" if receipt is None else json.dumps(receipt).encode(),
                         capture_output=True,timeout=10)
        if held:
            require(p.returncode==1 and not p.stdout)
            return None
        require(p.returncode==0 and not p.stderr)
        return load(p.stdout)

    git("init","--quiet","--object-format="+fmt)
    for path,body in (("package.json",before["manifest"]),("yarn.lock",before["lock"])):
        (root/path).write_bytes(body.encode())
    git("add","package.json","yarn.lock")
    git("commit","-qm","inert base")
    base=git("rev-parse","HEAD").decode().strip()
    index=(root/".git/index").read_bytes()
    receipt={"schema":1,"revision":base,"input":before,
             "frozen":{"yarn_version":VERSION,"yarn_archive_sha256":SHA256,
                       "manifest_sha256":sha256(before["manifest"].encode()),
                       "before_lock_sha256":sha256(before["lock"].encode()),
                       "after_lock_sha256":sha256(after["lock"].encode())}}
    created=native("branch-yarn-dedupe-highest",base,receipt=receipt)
    require(created["created"] is True)
    commit=created["commit"]
    tree=git("rev-parse",f"{commit}^{{tree}}").decode().strip()
    require(created["branch"]==f"renovo/{base}/{tree}" and
            git("show","-s","--format=%P",commit).decode().strip()==base and
            git("diff","--name-only",base,commit)==b"yarn.lock\n")
    state={"manifest":git("show",f"{commit}:package.json").decode(),
           "lock":git("show",f"{commit}:yarn.lock").decode()}
    require(state["manifest"]==before["manifest"] and state["lock"]==after["lock"])
    stage=native("stage-check-yarn-dedupe-highest",base,tree,commit,receipt=receipt)
    require(stage=={"files":1,"tree":tree,"commit":commit,"revision":base,
                    "reviewed_only":True,"remote_stage":False})
    native("stage-check",base,tree,commit,held=True)
    require(native("withdraw-local",base,tree,commit)=={"restored":False,"commit":commit})
    native("stage-check-yarn-dedupe-highest",base,tree,commit,receipt=receipt,held=True)
    native("restore-local",base,tree,commit,held=True)
    require(native("restore-yarn-dedupe-highest",base,tree,commit,receipt=receipt)
            =={"restored":True,"commit":commit})
    require(native("stage-check-yarn-dedupe-highest",base,tree,commit,receipt=receipt)==stage)
    native("stage-check",base,tree,commit,held=True)
    require(native("branch-yarn-dedupe-highest",base,receipt=receipt)==
            {"branch":created["branch"],"commit":commit,"created":False})
    require((root/".git/index").read_bytes()==index and
            git("rev-parse","HEAD").decode().strip()==base and
            (root/"package.json").read_bytes()==before["manifest"].encode() and
            (root/"yarn.lock").read_bytes()==before["lock"].encode())
    return state

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference",type=Path)
    parser.add_argument("--archive",type=Path,required=True)
    parser.add_argument("--node",type=Path,required=True)
    parser.add_argument("--binary",type=Path,required=True)
    parser.add_argument("--reviewed-local",action="store_true",
                        help="also verify a sealed local branch/recovery and freeze the committed lock")
    args=parser.parse_args()
    verify(args.reference)
    cases=list(oracle.fixtures())
    require(load(oracle.CAPTURE.read_bytes()) == {"cases": cases})
    binary=args.binary.resolve(strict=True)
    node=args.node.resolve(strict=True)
    native=oracle.native(binary,cases)
    results=[]
    with tempfile.TemporaryDirectory(prefix="yarn-classic-frozen-") as tmp:
        root=Path(tmp)
        tool=root/"tool"
        cli=unpack_tool(args.archive,tool)
        for idx,case in enumerate(cases):
            if case["expected"] is None:
                continue
            before=case["input"]
            after=case["repeat"]
            p=subprocess.run([binary,"preview-yarn-dedupe-highest"],cwd=root,env={},
                             input=json.dumps(before).encode(),capture_output=True,timeout=10)
            require(p.returncode==0 and not p.stderr and load(p.stdout)==case["expected"])
            for label,state in (("original",before),("deduped",after)):
                report=run_install(node,tool,cli,root/f"{idx}-{label}",state,before["trusted"])
                results.append({"name":case["name"],"state":label,**report})
            if args.reviewed_local and case["expected"]["moved_selectors"]:
                fmt="sha1" if idx%2==0 else "sha256"
                committed=reviewed_local(binary,root/f"{idx}-git",case,fmt)
                report=run_install(node,tool,cli,root/f"{idx}-committed",committed,before["trusted"])
                results.append({"name":case["name"],"state":"committed","git":fmt,**report})
        for negative in ("missing","corrupt"):
            report=run_install(node,tool,cli,root/f"negative-{negative}",cases[0]["input"],
                               cases[0]["input"]["trusted"],negative=negative)
            results.append(report)
    print(json.dumps({"yarn":VERSION,"native":native,"frozen":results,
                      "sandbox_preflights":len(results),"package_scripts":0},sort_keys=True))


if __name__=="__main__":
    main()
