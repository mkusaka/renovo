"""Independent fixed Go SDK checksum history replay over an inert local file proxy."""
import argparse
import base64
from copy import deepcopy
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import zipfile

from compare import load, require

SDK = "go1.27.5"
LEAF, KEEP = "example.invalid/leaf", "example.invalid/keep"
OLD, NEW, HISTORIC = "v1.0.0", "v1.1.0", "v1.0.0-rc.1"
BASE = "a" * 40
APP = ('package project\nimport ("example.invalid/leaf";"example.invalid/keep")\n'
       'var _ = leaf.Value\nvar _ = keep.Value\n')
CAPTURE = Path(__file__).resolve().parents[1] / "tests/support/go_leaf_sums.json"
BAD = b"renovo: invalid or unsupported Go leaf checksum transaction\n"


def hash1(files):
    lines = b"".join(hashlib.sha256(files[path]).hexdigest().encode() + b"  " + path.encode() + b"\n"
                     for path in sorted(files))
    return "h1:" + base64.b64encode(hashlib.sha256(lines).digest()).decode()


def module_files(module, version):
    name = module.rsplit("/", 1)[1]
    mod = f"module {module}\n\ngo 1.24.0\n".encode()
    source = f'package {name}\n\nconst Value = "{version}"\n'.encode()
    return {"go.mod": mod, name + ".go": source}


def receipt(module, version, files=None):
    files = module_files(module, version) if files is None else files
    full = {f"{module}@{version}/{path}": data for path, data in files.items()}
    return dict(module=module, version=version, leaf=True,
                zip_sum=hash1(full), mod_sum=hash1({"go.mod": files["go.mod"]}),
                files_base64={path: base64.b64encode(data).decode() for path, data in sorted(files.items())})


def archive(module, version):
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w") as packed:
        for path, data in sorted(module_files(module, version).items()):
            entry = zipfile.ZipInfo(f"{module}@{version}/{path}", (2020, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            packed.writestr(entry, data)
    return buffer.getvalue()


def project(leaf, keep):
    return ("module example.invalid/project\n\ngo 1.24.0\n\nrequire (\n"
            f"\t{KEEP} {keep}\n\t{LEAF} {leaf}\n)\n")


def rows(module, version):
    row = receipt(module, version)
    return (f'{module} {version} {row["zip_sum"]}\n'
            f'{module} {version}/go.mod {row["mod_sum"]}\n')


def cases():
    base_rows = rows(KEEP, OLD) + rows(LEAF, OLD)
    # Each expected output is defined explicitly from the fixture's known
    # retained history and the independently computed target checksums.
    layouts = [
        ("default", "", (NEW, OLD), base_rows,
         base_rows + rows(LEAF, NEW), 1),
        ("nested-both", "apps/go/", (NEW, NEW), base_rows,
         rows(KEEP, OLD) + rows(KEEP, NEW) + rows(LEAF, OLD) + rows(LEAF, NEW), 2),
        ("historic-existing", "", (NEW, OLD),
         rows(KEEP, OLD) + rows(LEAF, HISTORIC) + rows(LEAF, OLD) + rows(LEAF, NEW),
         rows(KEEP, OLD) + rows(LEAF, HISTORIC) + rows(LEAF, OLD) + rows(LEAF, NEW), 1),
        ("partial-existing", "", (NEW, OLD), base_rows + rows(LEAF, NEW).splitlines(keepends=True)[0],
         base_rows + rows(LEAF, NEW), 1),
    ]
    for label, prefix, (leaf, keep), original, final, count in layouts:
        manifest, lock = prefix + "go.mod", prefix + "go.sum"
        current = {manifest: project(OLD, OLD), lock: original}
        expected = {manifest: project(leaf, keep), lock: final}
        updates, trusted = [], [receipt(KEEP, OLD), receipt(LEAF, OLD)]
        for module, version in ((KEEP, keep), (LEAF, leaf)):
            if version != OLD:
                trusted.append(receipt(module, version))
                updates.append(dict(dep=dict(manager="gomod", datasource="go", name=module,
                                             file=manifest, current=OLD), next=version))
        require(len(updates) == count)
        payload = dict(revision=BASE, files=current, group=dict(name="go-leaf", updates=updates),
                       trusted=trusted)
        yield dict(name=label, manifest=manifest, lock=lock, payload=payload, expected=expected)


def bad_evidence():
    dependencies = module_files(LEAF, NEW)
    dependencies["go.mod"] += b"\nrequire example.invalid/transitive v1.0.0\n"
    floor = module_files(LEAF, NEW)
    floor["go.mod"] = floor["go.mod"].replace(b"1.24.0", b"1.25.0")
    alias = module_files(LEAF, NEW)
    alias["LEAF.go"] = alias["leaf.go"]
    ancestor = module_files(LEAF, NEW)
    ancestor["ambiguous"] = b"file"
    ancestor["ambiguous/child.go"] = b"package child\n"
    return [receipt(LEAF, NEW, files) for files in (dependencies, floor, alias, ancestor)]


def fixture_document():
    return {"cases": list(cases()), "bad_evidence": bad_evidence()}


def create_proxy(root):
    proxy = root / "proxy"
    for module, versions in ((LEAF, (HISTORIC, OLD, NEW)), (KEEP, (OLD, NEW))):
        directory = proxy / module / "@v"
        directory.mkdir(parents=True)
        (directory / "list").write_text("\n".join(versions) + "\n")
        for version in versions:
            files = module_files(module, version)
            (directory / (version + ".mod")).write_bytes(files["go.mod"])
            (directory / (version + ".zip")).write_bytes(archive(module, version))
            (directory / (version + ".info")).write_text(
                json.dumps(dict(Version=version, Time="2020-01-01T00:00:00Z")))
    return proxy


def env_for(root, label, go, proxy):
    home = root / ("home-" + label)
    home.mkdir()
    return dict(HOME=str(home), PATH=str(go.parent) + ":/usr/bin:/bin",
                GOPATH=str(home / "gopath"), GOMODCACHE=str(home / "modcache"),
                GOCACHE=str(home / "cache"), GOENV="off", GOWORK="off",
                GOPROXY=proxy.as_uri(), GOSUMDB="off", GOPRIVATE="", GONOSUMDB="",
                GONOPROXY="", GOTOOLCHAIN="local", GOVCS="*:off", CGO_ENABLED="0",
                GOTELEMETRY="off")


def observe(root, go, proxy, label, manifest, sums=None, tidy=False):
    work = root / ("project-" + label)
    work.mkdir()
    (work / "go.mod").write_bytes(manifest.encode())
    (work / "project.go").write_bytes(APP.encode())
    if sums is not None:
        (work / "go.sum").write_bytes(sums.encode())
    env = env_for(root, label, go, proxy)

    def run(*arguments):
        result = subprocess.run([go, *arguments], cwd=work, env=env, capture_output=True,
                                check=True, timeout=45)
        return result.stdout

    # Current pinned Go uses go get for the default Renovate artifact
    # path. No package is built or executed. The proxy is local file://.
    run("get", "-t", "./...")
    if tidy:
        run("mod", "tidy")
    require((work / "project.go").read_bytes() == APP.encode())
    result = dict(mod=(work / "go.mod").read_bytes().decode(),
                  sums=(work / "go.sum").read_bytes().decode())
    for module, version in ((LEAF, NEW if f"{LEAF} {NEW}" in result["mod"] else OLD),
                            (KEEP, NEW if f"{KEEP} {NEW}" in result["mod"] else OLD)):
        downloaded = load(run("mod", "download", "-json", f"{module}@{version}"))
        approved = receipt(module, version)
        require(downloaded["Sum"] == approved["zip_sum"] and downloaded["GoModSum"] == approved["mod_sum"])
    require(run("mod", "verify").strip() == b"all modules verified")
    run("list", "-mod=readonly", "-m", "all")
    require((work / "go.mod").read_bytes().decode() == result["mod"]
            and (work / "go.sum").read_bytes().decode() == result["sums"])
    return result


def branch_replay(root, go, proxy, binary, case, index, *, reviewed_stage=False, reviewed_restore=False):
    """Create only a local disposable candidate; generic stage/restore remain held."""
    repo = root / ("branch-" + case["name"])
    repo.mkdir()
    git_env = dict(PATH=os.environ["PATH"], GIT_CONFIG_NOSYSTEM="1",
                   GIT_CONFIG_GLOBAL=os.devnull, GIT_TERMINAL_PROMPT="0")

    def git(*args):
        run = subprocess.run(["git", "-c", "user.name=Fixture", "-c",
                              "user.email=fixture@example.invalid", "-c",
                              "commit.gpgSign=false", "-c", "core.hooksPath="+os.devnull, *args],
                             cwd=repo, env=git_env, capture_output=True, check=True, timeout=30)
        return run.stdout

    def write(path, raw):
        target=repo/path
        target.parent.mkdir(parents=True,exist_ok=True)
        target.write_bytes(raw.encode())

    def native(args, request=None, hold=None):
        run=subprocess.run([binary,*args],cwd=repo,env={"PATH":os.environ["PATH"]},
                           input=json.dumps(request if request is not None else {}).encode(),
                           capture_output=True,timeout=30)
        if hold:
            require(run.returncode==1 and run.stderr==hold and not run.stdout)
            return None
        require(not run.returncode and not run.stderr)
        return load(run.stdout)

    git("init","-q","-b","main","--object-format="+("sha1" if index%2==0 else "sha256"))
    request=deepcopy(case["payload"])
    manifest,lock=case["manifest"],case["lock"]
    source=manifest.removesuffix("go.mod")+"project.go"
    for path,raw in request["files"].items():
        write(path,raw)
    write(source,APP)
    write("README.md","base\n")
    write("notes.txt","base\n")
    git("add",".")
    git("commit","-qm","base")
    base=git("rev-parse","HEAD").decode().strip()
    request["revision"]=base
    write(manifest,"dirty manifest\n")
    write(lock,"dirty sum\n")
    write("README.md","dirty readme\n")
    write("notes.txt","staged note\n")
    git("add","notes.txt")
    status=git("status","--porcelain")
    index_tree=git("write-tree")
    published=native(["branch-go-leaf-sums","go-leaf",base],request)
    commit=published["commit"]
    tree=git("show","-s","--format=%T",commit).decode().strip()
    require(published["created"] is True and published["branch"]==f"renovo/{base}/{tree}")
    require(git("show","-s","--format=%P",commit).decode().strip()==base)
    candidate={path:git("show",f"{commit}:{path}").decode() for path in (manifest,lock)}
    require(candidate==case["expected"] and git("show",f"{commit}:{source}").decode()==APP)
    changed={manifest}
    if request["files"][lock]!=candidate[lock]:
        changed.add(lock)
    require(set(git("diff","--name-only",base,commit).decode().splitlines())==changed)
    repeated=native(["branch-go-leaf-sums","go-leaf",base],request)
    require(repeated["created"] is False and repeated["commit"]==commit)
    # Re-run the actual SDK on the candidate's exact committed bytes in a
    # fresh local-only cache. No Git checkout of proposed code occurs.
    frozen=observe(root,go,proxy,"branch-frozen-"+case["name"],candidate[manifest],candidate[lock])
    require(frozen==dict(mod=candidate[manifest],sums=candidate[lock]))
    if reviewed_stage:
        checked=native(["stage-check-go-leaf-sums","go-leaf",base,tree,commit],request)
        require(checked==dict(files=len(changed),revision=base,tree=tree,commit=commit,
                              reviewed_only=True,remote_stage=False))
    native(["stage-check",base,tree,commit],hold=b"renovo: remote state differs from approval\n")
    withdrawn=native(["withdraw-local",base,tree,commit])
    require(withdrawn["restored"] is False)
    if reviewed_stage:
        native(["stage-check-go-leaf-sums","go-leaf",base,tree,commit],request,
               hold=b"renovo: Go reviewed local stage check failed\n")
    native(["restore-local",base,tree,commit],hold=b"renovo: Go module artifact verification required\n")
    require(git("rev-parse",f"refs/renovo/recovery/{base}/{tree}").decode().strip()==commit)
    native(["branch-go-leaf-sums","go-leaf",base],request,hold=b"renovo: Go leaf branch publication failed\n")
    if reviewed_restore:
        restored=native(["restore-go-leaf-sums","go-leaf",base,tree,commit],request)
        require(restored==dict(restored=True,commit=commit))
        require(git("rev-parse",f"refs/heads/renovo/{base}/{tree}").decode().strip()==commit)
        require(f"refs/renovo/recovery/{base}/{tree}" not in git("show-ref").decode())
        if reviewed_stage:
            checked=native(["stage-check-go-leaf-sums","go-leaf",base,tree,commit],request)
            require(checked==dict(files=len(changed),revision=base,tree=tree,commit=commit,
                                  reviewed_only=True,remote_stage=False))
        native(["stage-check",base,tree,commit],hold=b"renovo: remote state differs from approval\n")
        repeated=native(["branch-go-leaf-sums","go-leaf",base],request)
        require(repeated["created"] is False and repeated["commit"]==commit)
    require(git("status","--porcelain")==status and git("write-tree")==index_tree
            and git("rev-parse","HEAD").decode().strip()==base)
    return len(changed)==1


def replay(root, go, binary=None, *, branch=False, reviewed_stage=False, reviewed_restore=False):
    version = subprocess.run([go, "version"], cwd=root, env={"GOTOOLCHAIN": "local"},
                             check=True, capture_output=True, timeout=20)
    require(version.stdout.decode().split()[2] == SDK)
    proxy = create_proxy(root)
    base = observe(root, go, proxy, "base", project(OLD, OLD))
    require(base == dict(mod=project(OLD, OLD), sums=rows(KEEP, OLD) + rows(LEAF, OLD)))
    fixtures = list(cases())
    for case in fixtures:
        expected, manifest, lock = case["expected"], case["manifest"], case["lock"]
        result = observe(root, go, proxy, case["name"], expected[manifest], case["payload"]["files"][lock])
        require(result == dict(mod=expected[manifest], sums=expected[lock]))
    tidy = observe(root, go, proxy, "tidy-reference", project(NEW, OLD), base["sums"], tidy=True)
    require(tidy == dict(mod=project(NEW, OLD), sums=rows(KEEP, OLD) + rows(LEAF, NEW)))
    metrics = dict(sdk=SDK, independent_default=4, historical_preservation=4,
                   separate_tidy_reference=1, old_reference=1)
    if binary is None:
        return metrics

    def native(args, payload, hold=None):
        out = subprocess.run([binary, *args], cwd=root, env={}, capture_output=True,
                             timeout=30, input=json.dumps(payload).encode())
        if hold:
            require(out.returncode == 1 and out.stderr == hold and not out.stdout)
            return None
        require(not out.returncode and not out.stderr)
        return load(out.stdout)

    for case in fixtures:
        request, expected = case["payload"], case["expected"]
        manifest, lock = case["manifest"], case["lock"]
        releases = {f"go:{LEAF}": [NEW if f"{LEAF} {NEW}" in expected[manifest] else OLD],
                    f"go:{KEEP}": [NEW if f"{KEEP} {NEW}" in expected[manifest] else OLD]}
        snapshot = dict(files=request["files"], config="{groupName:'go-leaf'}", releases=releases)
        plan = native(["plan"], snapshot)
        group, = plan["groups"]
        updates = [update for job in group["jobs"] for update in job["updates"]]
        require(updates == request["group"]["updates"])
        native(["patch", "go-leaf"], snapshot, hold=b"renovo: Go module artifact verification required\n")
        patch = native(["verify-go-leaf-sums", "go-leaf", BASE], request)
        require(patch == expected)
        result = observe(root, go, proxy, "native-" + case["name"], patch[manifest], patch[lock])
        require(result == dict(mod=patch[manifest], sums=patch[lock]))
        require(not native(["plan"], dict(snapshot, files=patch))["groups"])
        native(["verify-go-leaf-sums", "go-leaf", BASE], dict(request, files=patch), hold=BAD)
        coverage = native(["inspect-go-sums"], dict(schema=1, manifest=patch[manifest], lock=patch[lock]))
        require(coverage["complete"] is True)
    metrics.update(native_byte_matches=4, native_verified_repeats=4, ordinary_holds=4,
                   empty_replans=4, stale_holds=4, complete_sums=4)
    if branch:
        unchanged_sums=sum(branch_replay(root,go,proxy,binary,case,index,reviewed_stage=reviewed_stage,reviewed_restore=reviewed_restore)
                           for index,case in enumerate(fixtures))
        require(unchanged_sums==1)
        metrics.update(reviewed_local_branches=4, branch_exact_pairs=4, same_commit_retries=4,
                       branch_frozen_repeats=4, unchanged_sum_branches=unchanged_sums,
                       generic_stage_holds=4, withdrawals=4, generic_restore_holds=4,
                       withdrawn_republish_holds=4)
        if reviewed_stage:
            metrics.update(reviewed_local_stage_checks=4,withdrawn_reviewed_stage_holds=4,
                           unchanged_sum_stage_checks=unchanged_sums)
        if reviewed_restore:
            metrics.update(reviewed_local_restores=4,restored_generic_stage_holds=4,
                           restored_same_commit_retries=4)
            if reviewed_stage:
                metrics.update(restored_reviewed_stage_checks=4)
    return metrics


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--go", type=Path, required=True)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--branch", action="store_true", help="also compare explicit reviewed local Git branches")
    parser.add_argument("--stage-check", action="store_true", help="also compare read-only reviewed local candidates")
    parser.add_argument("--restore", action="store_true", help="also compare exact receipt-bound local Go recovery")
    args = parser.parse_args()
    if args.branch and args.binary is None:
        parser.error("--branch requires --binary")
    if (args.stage_check or args.restore) and not args.branch:
        parser.error("--stage-check or --restore requires --branch")
    try:
        require(load(CAPTURE.read_bytes()) == fixture_document())
        with tempfile.TemporaryDirectory() as directory:
            result = replay(Path(directory), args.go.resolve(strict=True),
                            args.binary.resolve(strict=True) if args.binary else None, branch=args.branch, reviewed_stage=args.stage_check, reviewed_restore=args.restore)
        print(json.dumps(result, sort_keys=True))
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "Go leaf checksum replay failed\n")


if __name__ == "__main__":
    main()
