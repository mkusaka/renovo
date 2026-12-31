"""Fixed uv actual locks from one synthetic PEP503 private HTTPS index.

Only the fixed metadata-only wheel fixture, synthetic TLS authority, fixed
uv executable, pinned Node and explicit Python interpreter are allowed.
Private loopback-only user/net/mount/PID namespaces, no host credentials,
third-party Python site-packages, external routes, builds or installs.
"""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib

from compare import load, require
from helm_https_mirror_reference import SETUP
from uv_leaf_schema_reference import records, sha, VERSION
from uv_lock_boundary_oracle import FIXTURE, PACKAGE
from yarn_classic_frozen_reference import RUNTIME_LIBS

HOST = "wheels.example.invalid"
REPO = f"https://{HOST}:18443/simple"
ARTIFACTS = f"https://{HOST}:18443/packages"
UV_SHA = "47c768c92ed361f861eb2dad29f78737499b32cb5c4580cbac094fcba02d68b4"
SERVER = Path(__file__).resolve().with_name("uv_https_mirror_runtime.js")
CAPTURE = Path(__file__).resolve().parents[1] / "tests" / "support" / "uv_https_leaf_lock.json"
CAPTURE_SHA = "336f012ee86b94d6ea7045d078a3a703fb1fe22c88c739ca3a34d35412379420"
PYTHON_LIBS = ("/lib/x86_64-linux-gnu/libutil.so.1",
               "/lib/x86_64-linux-gnu/librt.so.1",
               "/lib/x86_64-linux-gnu/libnss_files.so.2")


def mirror_files(mirror, fixture):
    mirror.mkdir()
    trusted = records(fixture.read_bytes(), mirror)
    anchors = []
    for row in sorted(trusted["old"] + trusted["new"], key=lambda row: row["filename"]):
        name = row["filename"]
        anchors.append(f'<a href="{ARTIFACTS}/{name}#sha256={row["sha256"]}">{name}</a>')
    index = "<!DOCTYPE html>\n<html><body>\n" + "\n".join(anchors) + "\n</body></html>\n"
    (mirror / "index.html").write_text(index)
    (mirror / "root.html").write_text(
        f'<!DOCTYPE html><html><body><a href="/simple/{PACKAGE}/">{PACKAGE}</a></body></html>\n')
    return trusted


def synthetic_tls(tls):
    tls.mkdir(mode=0o700)
    # Rustls deliberately rejects a CA certificate used as an end entity.
    # Generate a separate synthetic CA and CA:false SAN server leaf; the
    # private CA signing key and CSR remain *outside* the sandbox mount.
    signing = tls.parent / "ca-build"
    signing.mkdir(mode=0o700)
    def run(*args):
        subprocess.run(["/usr/bin/openssl", *args], cwd=signing, env={}, input=b"",
                       capture_output=True, check=True, timeout=10)
    run("req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256",
        "-nodes", "-days", "1", "-subj", "/CN=Renovo synthetic private uv CA",
        "-addext", "basicConstraints=critical,CA:TRUE",
        "-addext", "keyUsage=critical,keyCertSign,cRLSign",
        "-keyout", str(signing / "ca.key"), "-out", str(tls / "ca.pem"))
    run("req", "-new", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256",
        "-nodes", "-subj", f"/CN={HOST}", "-keyout", str(tls / "key.pem"),
        "-out", str(signing / "leaf.csr"))
    extensions = signing / "leaf.ext"
    extensions.write_text(f"subjectAltName=DNS:{HOST}\n"
                          "basicConstraints=critical,CA:FALSE\n"
                          "keyUsage=critical,digitalSignature\n"
                          "extendedKeyUsage=serverAuth\n")
    run("x509", "-req", "-in", str(signing / "leaf.csr"), "-CA", str(tls / "ca.pem"),
        "-CAkey", str(signing / "ca.key"), "-set_serial", "1", "-days", "1",
        "-extfile", str(extensions), "-out", str(tls / "cert.pem"))
    run("verify", "-CAfile", str(tls / "ca.pem"), "-verify_hostname", HOST, str(tls / "cert.pem"))
    require({item.name for item in tls.iterdir()} == {"ca.pem", "cert.pem", "key.pem"})
    for name in ("ca.pem", "cert.pem", "key.pem"):
        (tls / name).chmod(0o400)


def sandbox(uv, node, python, private, wheel_fixture):
    require(sha(uv.read_bytes()) == UV_SHA)
    require(python.name == "python3.12")
    stdlib = python.parent.parent / "lib" / "python3.12"
    require((stdlib / "os.py").is_file() and (stdlib / "site-packages").is_dir())
    fixture, mirror, tls, empty = (private / item for item in ("fixture", "mirror", "tls", "empty"))
    fixture.mkdir()
    empty.mkdir()
    for name in ("home", "cache"):
        (fixture / name).mkdir()
    trusted = mirror_files(mirror, wheel_fixture)
    synthetic_tls(tls)
    hosts = private / "hosts"
    hosts.write_text(f"127.0.0.1 {HOST}\n")
    namespaces = [os.readlink(f"/proc/self/ns/{name}") for name in ("net", "mnt", "pid")]
    command = ["/usr/bin/unshare", "-Urn", "--", "/usr/bin/python3", "-I", "-c", SETUP,
               namespaces[0], "/usr/bin/bwrap", "--unshare-user", "--disable-userns",
               "--assert-userns-disabled", "--unshare-pid", "--unshare-ipc", "--unshare-uts",
               "--unshare-cgroup-try", "--share-net", "--die-with-parent", "--new-session",
               "--cap-drop", "ALL", "--clearenv", "--proc", "/proc", "--dev", "/dev",
               "--tmpfs", "/tmp", "--ro-bind", str(uv), "/tool/uv",
               "--ro-bind", str(node), "/runtime/node",
               "--ro-bind", str(python), "/python/bin/python3.12",
               "--ro-bind", str(stdlib), "/python/lib/python3.12",
               "--ro-bind", str(empty), "/python/lib/python3.12/site-packages",
               "--ro-bind", str(SERVER), "/probe.js", "--ro-bind", str(mirror), "/mirror",
               "--ro-bind", str(tls), "/tls", "--ro-bind", str(hosts), "/etc/hosts",
               "--bind", str(fixture), "/fixture"]
    for library in RUNTIME_LIBS + PYTHON_LIBS:
        command.extend(("--ro-bind", library, library))
    environment = {"PATH": "/tool:/runtime:/python/bin", "HOME": "/fixture/home",
                   "USER": "fixture", "TMPDIR": "/tmp", "UV_CACHE_DIR": "/fixture/cache",
                   "UV_NO_CONFIG": "1", "UV_NO_PYTHON_DOWNLOADS": "1",
                   "UV_HTTP_RETRIES": "0", "UV_HTTP_TIMEOUT": "5",
                   "UV_NO_PROGRESS": "1", "SSL_CERT_FILE": "/tls/ca.pem",
                   "GIT_CONFIG_NOSYSTEM": "1", "GIT_TERMINAL_PROMPT": "0",
                   "PYTHONNOUSERSITE": "1", "PYTHONDONTWRITEBYTECODE": "1"}
    for key, value in environment.items():
        command.extend(("--setenv", key, value))
    command.extend(("--remount-ro", "/", "--chdir", "/fixture", "/runtime/node",
                    "/probe.js", *namespaces))
    result = subprocess.run(command, cwd=private, env={}, input=b"",
                            capture_output=True, timeout=110)
    if result.returncode:
        raise AssertionError(("isolated uv HTTPS witness", result.stdout.decode(errors="replace"),
                              result.stderr.decode(errors="replace")))
    require(not result.stderr)
    observed = load(result.stdout)
    require(observed["private_tls_preflight"] == 1 and observed["untrusted_ca_hold"] == 1
            and observed["untrusted_ca_http_requests"] == 0 and observed["updates"] == 2
            and observed["locked_repeats"] == 2 and observed["stale_locked_hold"] == 1
            and observed["external_registry_requests"] == 0 and observed["installs"] == 0
            and observed["builds"] == 0)
    cases = []
    for side, version in (("old", "1.0.0"), ("new", "1.1.0")):
        manifest = (fixture / f"{side}-manifest.toml").read_text()
        lock = (fixture / f"{side}-lock.toml").read_text()
        require(str(private) not in manifest + lock and "/fixture/" not in lock)
        parsed = tomllib.loads(lock)
        require(parsed["version"] == 1 and parsed["revision"] == 5
                and parsed["requires-python"] == "==3.12.*" and len(parsed["package"]) == 2)
        root, = [p for p in parsed["package"] if p["name"] == "fixture-root"]
        leaf, = [p for p in parsed["package"] if p["name"] == PACKAGE]
        require(root["source"] == {"virtual": "."} and root["version"] == "0.1.0"
                and root["dependencies"] == [{"name": PACKAGE}]
                and root["metadata"] == {"requires-dist": [{"name": PACKAGE, "specifier": "==" + version}]}
                and leaf["version"] == version and leaf["source"] == {"registry": REPO}
                and "sdist" not in leaf)
        by_name = {r["filename"]: r for r in trusted[side]}
        require(len(leaf["wheels"]) == len(by_name))
        seen = set()
        hashes = sizes = 0
        for wheel in leaf["wheels"]:
            url = wheel["url"]
            name = url.removeprefix(ARTIFACTS + "/")
            require(url == f"{ARTIFACTS}/{name}" and name in by_name and name not in seen)
            seen.add(name)
            receipt = by_name[name]
            if "hash" in wheel:
                require(wheel["hash"] == "sha256:" + receipt["sha256"])
                hashes += 1
            if "size" in wheel:
                require(wheel["size"] == receipt["size"])
                sizes += 1
        require(seen == set(by_name) and hashes == 3 and sizes == 0
                and all(set(wheel) == {"url", "hash"} for wheel in leaf["wheels"]))
        cases.append({"side": side, "manifest": manifest, "lock": lock,
                      "wheel_receipts": trusted[side], "lock_hashes_bound": hashes,
                      "lock_sizes_bound": sizes, "wheel_fields":
                        sorted(set().union(*(set(w) for w in leaf["wheels"])))})
    require(observed["fixture_archive_paths"] ==
            [f"/packages/renovo_example_leaf-{v}-cp312-cp312-manylinux_2_17_x86_64.whl"
             for v in ("1.0.0", "1.1.0")])
    return {"schema": 1, "fixture": "uv-private-https-pep503-v1", "authority": REPO,
            "uv_version": VERSION, "uv_binary_sha256": UV_SHA, "python_sha256": sha(python.read_bytes()),
            "index_sha256": sha((mirror / "index.html").read_bytes()),
            "index": (mirror / "index.html").read_text(), "cases": cases, **observed}


def native_existing(binary, captured, fixture):
    sample = load(fixture.read_bytes())["request"]["trusted"][0]
    for case in captured["cases"]:
        mapping = {r["filename"]: r["data_base64"] for r in sample[case["side"]]}
        trusted = [{**r, "data_base64": mapping[r["filename"]]} for r in case["wheel_receipts"]]
        request = {"schema": 1, "manifest": case["manifest"], "lock": case["lock"], "trusted": trusted}
        result = subprocess.run([binary, "inspect-uv-leaf-lock"], env={}, capture_output=True,
                                input=json.dumps(request).encode(), timeout=10)
        require(result.returncode == 1 and not result.stdout)
    return {"remote_authority_hold": 2, "artifact_verified": False}



def pair_request(captured, fixture):
    sample = load(fixture.read_bytes())["request"]["trusted"][0]
    snapshots = []
    for case in captured["cases"]:
        mapping = {r["filename"]: r["data_base64"] for r in sample[case["side"]]}
        trusted = [{**r, "data_base64": mapping[r["filename"]]} for r in case["wheel_receipts"]]
        snapshots.append({"manifest": case["manifest"], "lock": case["lock"],
                          "manifest_sha256": sha(case["manifest"].encode()),
                          "lock_sha256": sha(case["lock"].encode()), "trusted": trusted})
    return {"schema": 1, "authority": REPO, "package": PACKAGE, "current": "1.0.0", "next": "1.1.0",
            "tool": {"version": VERSION, "python_version": captured["python_version"],
                     "archive_sha256": "58264a947daa2a6da71cd7d63542c0cb3369e70aec905fa13d936d7c67c93b28",
                     "binary_sha256": UV_SHA},
            "index": {"package_url": f"{REPO}/{PACKAGE}/", "html": captured["index"],
                      "sha256": captured["index_sha256"]},
            "original": snapshots[0], "candidate": snapshots[1]}


def native_pair(binary, captured, fixture):
    from copy import deepcopy
    request = pair_request(captured, fixture)
    def run(value, held=False):
        result = subprocess.run([binary, "review-uv-https-leaf-lock-pair"], env={},
                                capture_output=True, input=json.dumps(value).encode(), timeout=10)
        if held:
            require(result.returncode == 1 and not result.stdout)
            return None
        require(result.returncode == 0 and not result.stderr)
        return load(result.stdout)
    require(run(request) == {
        "schema": 1, "authority": REPO, "root": "fixture-root", "package": PACKAGE,
        "current": "1.0.0", "next": "1.1.0", "index_sha256": request["index"]["sha256"],
        "index_wheels": 6, "original_manifest_sha256": request["original"]["manifest_sha256"],
        "original_lock_sha256": request["original"]["lock_sha256"],
        "candidate_manifest_sha256": request["candidate"]["manifest_sha256"],
        "candidate_lock_sha256": request["candidate"]["lock_sha256"],
        "original_wheel_order": [r["filename"] for r in request["original"]["trusted"]],
        "candidate_wheel_order": [r["filename"] for r in request["candidate"]["trusted"]],
        "supplied_receipts_sha256_verified": 6, "lock_hashes_bound": 6, "lock_sizes_bound": 0,
        "consistent": True, "tool_receipt_bound": True, "lock_hash_bound": True,
        "runtime_verified": False, "portable": False, "source_verified": False,
        "archive_metadata_verified": False, "artifact_verified": False,
        "publication_authorized": False})
    stale = deepcopy(request)
    stale["candidate"]["lock"] = stale["original"]["lock"]
    stale["candidate"]["lock_sha256"] = stale["original"]["lock_sha256"]
    run(stale, held=True)
    missing = deepcopy(request)
    missing["candidate"]["trusted"].pop()
    run(missing, held=True)
    substituted = deepcopy(request)
    for field in ("size", "data_base64"):
        substituted["candidate"]["trusted"][0][field] = substituted["original"]["trusted"][0][field]
    run(substituted, held=True)
    wrong = deepcopy(request)
    digest = wrong["candidate"]["trusted"][0]["sha256"]
    wrong["index"]["html"] = wrong["index"]["html"].replace(digest, "0" * 64)
    wrong["index"]["sha256"] = sha(wrong["index"]["html"].encode())
    run(wrong, held=True)
    return {"read_only_pair": 1, "lock_hashes_bound": 6, "lock_sizes_bound": 0,
            "stale_hold": 1, "missing_receipt_hold": 1, "substituted_archive_hold": 1,
            "independent_index_hash_hold": 1, "publication_authorized": False}

def typed_local(binary,captured,fixture):
    from copy import deepcopy
    receipt=pair_request(captured,fixture)
    counts={"typed_branches":0,"typed_stage_checks":0,"typed_restores":0,
            "bad_receipt_holds":0,"generic_stage_restore_holds":0}
    for object_format in ("sha1","sha256"):
        with tempfile.TemporaryDirectory(prefix="renovo-uv-reviewed-") as temp:
            root=Path(temp)
            repo,home=root/"repo",root/"home"
            repo.mkdir()
            home.mkdir()
            env={"PATH":"/usr/bin:/bin","HOME":str(home),"GIT_CONFIG_NOSYSTEM":"1",
                 "GIT_CONFIG_GLOBAL":"/dev/null","GIT_TERMINAL_PROMPT":"0",
                 "GIT_AUTHOR_NAME":"Fixture","GIT_AUTHOR_EMAIL":"fixture@example.invalid",
                 "GIT_COMMITTER_NAME":"Fixture","GIT_COMMITTER_EMAIL":"fixture@example.invalid"}
            def git(*args):
                return subprocess.run(["/usr/bin/git",*args],cwd=repo,env=env,input=b"",
                                      capture_output=True,check=True,timeout=10).stdout
            def call(args,data=None,hold=False):
                run=subprocess.run([str(binary),*args],cwd=repo,env=env,
                    input=json.dumps(data).encode() if data is not None else b"",
                    capture_output=True,timeout=15)
                if hold:
                    require(run.returncode==1 and not run.stdout)
                    return None
                require(run.returncode==0 and not run.stderr)
                return load(run.stdout)
            git("init","-q","-b","main","--object-format="+object_format)
            original={"pyproject.toml":receipt["original"]["manifest"],"uv.lock":receipt["original"]["lock"]}
            expected={"pyproject.toml":receipt["candidate"]["manifest"],"uv.lock":receipt["candidate"]["lock"]}
            for path,body in original.items():
                (repo/path).write_text(body)
            (repo/"README.md").write_text("inert unchanged fixture")
            git("add",".")
            git("commit","-qm","base")
            base=git("rev-parse","HEAD").decode().strip()
            request=dict(revision=base,review=receipt)
            bad=deepcopy(request)
            bad["review"]["original"]["trusted"][0]["data_base64"]="UEsDBAAAAA=="
            before=git("show-ref")
            require(call(["verify-uv-https-leaf-lock-pair",base],request)==expected)
            call(["branch-uv-https-leaf-lock-pair",base],bad,hold=True)
            require(git("show-ref")==before)
            branch=call(["branch-uv-https-leaf-lock-pair",base],request)
            commit=branch["commit"]
            tree=git("rev-parse",commit+"^{tree}").decode().strip()
            require(set(git("diff-tree","--no-commit-id","--name-only","-r",base,commit).decode().splitlines())==set(expected))
            for path,body in expected.items():
                require(git("show",commit+":"+path)==body.encode())
            counts["typed_branches"]+=1
            stage=["stage-check-uv-https-leaf-lock-pair",base,tree,commit]
            restore=["restore-uv-https-leaf-lock-pair",base,tree,commit]
            accepted=call(stage,request)
            require(accepted["files"]==2 and accepted["publication_authorized"] is False)
            counts["typed_stage_checks"]+=1
            call(stage,bad,hold=True)
            call(["stage-check",base,tree,commit],hold=True)
            call(["withdraw-local",base,tree,commit])
            call(restore,bad,hold=True)
            call(["restore-local",base,tree,commit],hold=True)
            counts["bad_receipt_holds"]+=3
            counts["generic_stage_restore_holds"]+=2
            require(git("rev-parse",f"refs/renovo/recovery/{base}/{tree}").decode().strip()==commit)
            require(call(restore,request)["restored"] is True)
            counts["typed_restores"]+=1
            require(call(stage,request)==accepted)
            retry=call(["branch-uv-https-leaf-lock-pair",base],request)
            require(retry["created"] is False and retry["commit"]==commit)
            require(git("rev-parse","HEAD").decode().strip()==base and not git("status","--porcelain"))
    return counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--uv", type=Path, required=True)
    parser.add_argument("--node", type=Path, required=True)
    parser.add_argument("--python", type=Path, required=True)
    parser.add_argument("--fixture", type=Path, default=FIXTURE)
    parser.add_argument("--binary", type=Path, help="confirm existing strict local UV inspector holds HTTPS")
    parser.add_argument("--review-binary", type=Path, help="also check the distinct read-only HTTPS pair")
    parser.add_argument("--typed-binary", type=Path, help="also check the exact private-source typed local lifecycle")
    parser.add_argument("--check-capture", action="store_true",
                        help="compare exact raw manifest/lock/index and receipt shape to frozen capture")
    parser.add_argument("--capture", type=Path, help="write exact actual synthetic capture to a new file")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="renovo-e-uv-https-") as tmp:
        observed = sandbox(args.uv.resolve(strict=True), args.node.resolve(strict=True),
                           args.python.resolve(strict=True), Path(tmp), args.fixture.resolve(strict=True))
    if args.check_capture:
        raw = CAPTURE.read_bytes()
        require(sha(raw) == CAPTURE_SHA)
        frozen = load(raw)
        for field in ("schema", "fixture", "authority", "uv_version", "uv_binary_sha256",
                      "python_version", "index", "index_sha256", "cases"):
            require(observed[field] == frozen[field])
    if args.binary:
        observed["native"] = native_existing(args.binary.resolve(strict=True), observed,
                                             args.fixture.resolve(strict=True))
    if args.review_binary:
        observed["review"] = native_pair(args.review_binary.resolve(strict=True), observed,
                                         args.fixture.resolve(strict=True))
    if args.typed_binary:
        observed["typed_local"] = typed_local(args.typed_binary.resolve(strict=True), observed, args.fixture.resolve(strict=True))
    if args.capture:
        with args.capture.open("x", encoding="utf-8") as handle:
            json.dump(observed, handle, indent=2, sort_keys=True)
            handle.write("\n")
    print(json.dumps(observed, sort_keys=True))


if __name__ == "__main__":
    main()
