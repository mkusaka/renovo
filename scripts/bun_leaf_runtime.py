"""Synthetic Bun artifact observations; run only in the isolated runner."""
import argparse
import base64
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
from threading import Thread
from urllib.parse import urlsplit

from compare import require
from npm_lock_only_artifacts import archive, integrity

NAME = "renovo-bun-leaf"
RETAINED = "renovo-bun-retained"
VERSIONS = {NAME: ("1.0.0", "1.1.0"), RETAINED: ("2.0.0",)}
REGISTRY = "http://127.0.0.1:18444/"
LOCK = "bun.lock"


def serve(packages):
    state = {"advanced": False, "unexpected": [], "requests": []}

    class Registry(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_GET(self):
            path = urlsplit(self.path).path.removeprefix("/")
            state["requests"].append(path)
            raw = None
            kind = "application/json"
            if path in VERSIONS:
                versions = VERSIONS[path] if state["advanced"] else VERSIONS[path][:1]
                records = {}
                for version in versions:
                    data = packages[path, version]
                    records[version] = dict(name=path, version=version, license="MIT",
                        dist=dict(tarball=f"{REGISTRY}{path}/-/{path}-{version}.tgz",
                                  integrity=integrity(data), shasum=hashlib.sha1(data).hexdigest()))
                raw = json.dumps(dict(name=path, versions=records,
                                      **{"dist-tags": {"latest": versions[-1]}})).encode()
            else:
                for (name,version), data in packages.items():
                    if path == f"{name}/-/{name}-{version}.tgz" and (
                            state["advanced"] or version == VERSIONS[name][0]):
                        raw, kind = data, "application/octet-stream"
                        break
            if raw is None:
                state["unexpected"].append(path)
                self.send_error(404)
                return
            self.send_response(200)
            self.send_header("Content-Type", kind)
            self.send_header("Content-Length", str(len(raw)))
            self.end_headers()
            self.wfile.write(raw)

    server = ThreadingHTTPServer(("127.0.0.1", 18444), Registry)
    thread = Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server, thread, state


def lock_document(text):
    # Bun emits trailing commas. Remove only commas outside JSON strings
    # whose next non-whitespace character closes an object/array.
    result = []
    quoted = escaped = False
    for index, char in enumerate(text):
        if quoted:
            result.append(char)
            if escaped:
                escaped = False
            elif char == "\\":
                escaped = True
            elif char == '"':
                quoted = False
            continue
        if char == '"':
            quoted = True
        if char == ",":
            following = index + 1
            while following < len(text) and text[following].isspace():
                following += 1
            if following < len(text) and text[following] in "]}":
                continue
        result.append(char)
    def unique(items):
        result = dict(items)
        require(len(result) == len(items))
        return result
    return json.loads("".join(result), object_pairs_hook=unique)


def manifest(spec):
    return json.dumps(dict(name="renovo-bun-fixture", version="0.1.0",
                           packageManager="bun@1.5.0",
                           dependencies={NAME: spec, RETAINED: "2.0.0"}), indent=2) + "\n"


def run_bun(root, tag, *extra):
    home = root / "home"
    home.mkdir(exist_ok=True)
    environ = {"HOME": str(home), "PATH": "/runtime:/usr/bin:/bin",
               "XDG_CACHE_HOME": str(home / (tag + "-xdg")),
               "XDG_CONFIG_HOME": str(home / "config"),
               "BUN_INSTALL_CACHE_DIR": str(home / (tag + "-bun")),
               "BUN_DISABLE_TELEMETRY": "1", "DO_NOT_TRACK": "1", "CI": "true"}
    return subprocess.run(["/runtime/bun", "install", "--ignore-scripts", "--lockfile-only", *extra],
                          cwd=root, env=environ, input=b"", capture_output=True, timeout=30)


def success(process):
    if process.returncode:
        raise RuntimeError(("isolated Bun CLI failed", process.returncode,
                            process.stderr.decode(errors="replace")[:2000]))


def capture(root, packages, expected_spec, selected_version):
    raw = (root / LOCK).read_text()
    doc = lock_document(raw)
    require(set(doc["workspaces"]) == {""} and set(doc["packages"]) == {NAME, RETAINED})
    require(doc["workspaces"][""]["dependencies"] == {NAME: expected_spec, RETAINED: "2.0.0"})
    origins = []
    for name, version in ((NAME, selected_version), (RETAINED, "2.0.0")):
        row = doc["packages"][name]
        require(len(row) == 4 and row[0] == f"{name}@{version}" and row[2] == {}
                and row[3] == integrity(packages[name,version]))
        # Custom source URI may be explicit or implicit. Observe which,
        # never replace it and pretend the actual raw source was the public registry.
        require(row[1] in ("", f"{REGISTRY}{name}/-/{name}-{version}.tgz"))
        origins.append("implicit" if not row[1] else "private-uri")
    require(not (root / "node_modules").exists() and not (root / "bun.lockb").exists())
    return raw, doc, origins


def paired(packages, state):
    with TemporaryDirectory(prefix="bun-paired-") as temp:
        root=Path(temp)
        (root/"bunfig.toml").write_text('[install]\nregistry = "'+REGISTRY+'"\n')
        old_manifest, new_manifest = manifest("1.0.0"), manifest("1.1.0")
        path = root/"package.json"
        path.write_text(old_manifest)
        state["advanced"]=False
        success(run_bun(root,"before"))
        before,before_doc,old_origins=capture(root,packages,"1.0.0","1.0.0")
        require(path.read_text()==old_manifest)
        state["advanced"]=True
        path.write_text(new_manifest)
        frozen=run_bun(root,"stale","--frozen-lockfile")
        require((root/LOCK).read_text()==before and path.read_text()==new_manifest)
        success(run_bun(root,"after"))
        after,after_doc,new_origins=capture(root,packages,"1.1.0","1.1.0")
        require(path.read_text()==new_manifest and before!=after)
        success(run_bun(root,"repeat","--frozen-lockfile"))
        require((root/LOCK).read_text()==after)
        require(before_doc["packages"][RETAINED]==after_doc["packages"][RETAINED])
        return dict(old_manifest=old_manifest,new_manifest=new_manifest,before=before,after=after,
                    old_origins=old_origins,new_origins=new_origins,
                    lock_versions=[before_doc["lockfileVersion"],after_doc["lockfileVersion"]],
                    config_versions=[before_doc.get("configVersion"),after_doc.get("configVersion")],
                    stale_frozen_status=frozen.returncode, frozen_repeat=True)


def maintenance(packages, state):
    with TemporaryDirectory(prefix="bun-maintenance-") as temp:
        root=Path(temp)
        (root/"bunfig.toml").write_text('[install]\nregistry = "'+REGISTRY+'"\n')
        original=manifest("^1.0.0")
        (root/"package.json").write_text(original)
        state["advanced"]=False
        success(run_bun(root,"before"))
        before,before_doc,old_origins=capture(root,packages,"^1.0.0","1.0.0")
        state["advanced"]=True
        # Fixed Renovate's lock-file-maintenance path deletes the old lock
        # before invoking the package manager again.
        (root/LOCK).unlink()
        success(run_bun(root,"after"))
        after,after_doc,new_origins=capture(root,packages,"^1.0.0","1.1.0")
        require((root/"package.json").read_text()==original and before!=after)
        success(run_bun(root,"repeat","--frozen-lockfile"))
        require((root/LOCK).read_text()==after)
        require(before_doc["packages"][RETAINED]==after_doc["packages"][RETAINED])
        return dict(manifest=original,before=before,after=after,old_origins=old_origins,
                    new_origins=new_origins,lock_versions=[before_doc["lockfileVersion"],after_doc["lockfileVersion"]],
                    config_versions=[before_doc.get("configVersion"),after_doc.get("configVersion")],
                    frozen_repeat=True)


def receipt(packages, version):
    data=packages[NAME,version]
    return dict(version=version,resolved=f"https://registry.npmjs.org/{NAME}/-/{NAME}-{version}.tgz",
                integrity=integrity(data),script_free_leaf=True,tgz_base64=base64.b64encode(data).decode())


def review_requests(report):
    """Derive complete mirror receipts from actual raw captured solver bytes."""
    packages={(name,version):archive(name,version) for name,versions in VERSIONS.items() for version in versions}
    def archive_row(name, version):
        data=packages[name,version]
        return dict(version=version,resolved=f"{REGISTRY}{name}/-/{name}-{version}.tgz",
                    integrity=integrity(data),script_free_leaf=True,tgz_base64=base64.b64encode(data).decode())
    result={}
    for mode in ("paired","maintenance"):
        pair=report[mode]
        raw_manifest=pair["old_manifest"] if mode=="paired" else pair["manifest"]
        target_manifest=pair["new_manifest"] if mode=="paired" else raw_manifest
        current="1.0.0" if mode=="paired" else "^1.0.0"
        receipts=[]
        original,target=lock_document(pair["before"]),lock_document(pair["after"])
        for name,versions in sorted(VERSIONS.items()):
            old,new=archive_row(name,versions[0]),archive_row(name,versions[-1])
            for graph,receipt in ((original,old),(target,new)):
                require(graph["packages"][name]==[name+"@"+receipt["version"],receipt["resolved"],{},receipt["integrity"]])
            receipts.append(dict(package=name,old=old,new=new))
        request=dict(revision="a"*40,registry=REGISTRY,mode=mode,
                     files={"package.json":raw_manifest,"bun.lock":pair["before"],
                            "bunfig.toml":'[install]\nregistry = "'+REGISTRY+'"\n'},
                     group=dict(name=mode,updates=[dict(dep=dict(name=NAME,file="package.json",manager="bun",
                                datasource="npm",current=current),next="1.1.0")]),trusted=receipts)
        expected={"bun.lock":pair["after"]}
        if target_manifest!=raw_manifest:
            expected["package.json"]=target_manifest
        result[mode]=dict(request=request,expected=expected)
    return result


def native_probe(binary, pair, packages):
    req=dict(revision="a"*40,group=dict(name="paired",updates=[
        dict(dep=dict(name=NAME,file="package.json",manager="bun",datasource="npm",current="1.0.0"),next="1.1.0")]),
        files={"package.json":pair["old_manifest"],"bun.lock":pair["before"]},
        trusted=[dict(package=NAME,old=receipt(packages,"1.0.0"),new=receipt(packages,"1.1.0"))])
    run=subprocess.run([binary,"verify-bun","paired","a"*40],env={"PATH":"/usr/bin:/bin"},
                       input=json.dumps(req).encode(),capture_output=True,timeout=15)
    require(run.returncode in (0,1))
    if run.returncode:
        require(not run.stdout)
        return dict(status=run.returncode,exact=False,request=req)
    result=json.loads(run.stdout)
    exact=result=={"package.json":pair["new_manifest"],"bun.lock":pair["after"]}
    return dict(status=run.returncode,exact=exact,request=req)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary",required=True)
    args=parser.parse_args()
    version=subprocess.run(["/runtime/bun","--version"],env={"PATH":"/runtime:/usr/bin:/bin"},
                           input=b"",capture_output=True,check=True,timeout=10)
    require(version.stdout.strip()==b"1.5.0")
    packages={(name,version):archive(name,version) for name,versions in VERSIONS.items() for version in versions}
    server,thread,state=serve(packages)
    try:
        pair=paired(packages,state)
        maintained=maintenance(packages,state)
        require(not state["unexpected"] and state["requests"])
        result=dict(bun_version="1.5.0",paired=pair,maintenance=maintained,native=native_probe(args.binary,pair,packages),
                    requests=state["requests"],install_scripts=0,package_builds=0,installed_packages=0)
        print(json.dumps(result,sort_keys=True))
    finally:
        server.shutdown()
        thread.join(timeout=10)
        server.server_close()


if __name__=="__main__":
    main()
