"""Fixed existing Go SDK ordinary grouped direct MVS source witness; local inert files only."""
import argparse
import base64
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tarfile
import tempfile
import zipfile

from compare import load, require
from go_leaf_oracle import SDK, OLD, NEW, env_for, hash1

SDK_ARCHIVE_SHA="174b28eaedab04ef98bf14ee72d24122d14f66fcde618c76028b61d9f88fff91"
SDK_ARCHIVE_SIZE=70771336
TOP="example.invalid/top"
MIDDLE="example.invalid/middle"
KEEP="example.invalid/keep"
ALPHA="example.invalid/alpha"
HIGHEST="v1.2.0"
APP=('package project\nimport ("example.invalid/alpha";"example.invalid/top";"example.invalid/keep")\n'
     'var _ = alpha.Value\nvar _ = top.Value\nvar _ = keep.Value\n')
# Two updated direct owners, differing exact lower bounds for the shared leaf.
GRAPH={(ALPHA,OLD):{MIDDLE:OLD},(ALPHA,NEW):{MIDDLE:NEW},
       (TOP,OLD):{MIDDLE:OLD},(TOP,NEW):{MIDDLE:HIGHEST},
       (KEEP,OLD):{MIDDLE:OLD},(MIDDLE,OLD):{},(MIDDLE,NEW):{},(MIDDLE,HIGHEST):{}}


def sha(data): return hashlib.sha256(data).hexdigest()


def sdk_identity(go,archive):
    # Retained, previously verified SDK only. No download or extraction.
    require(archive.stat().st_size==SDK_ARCHIVE_SIZE)
    require(sha(archive.read_bytes())==SDK_ARCHIVE_SHA)
    with tarfile.open(archive,"r:gz") as source:
        member=source.getmember("go/bin/go")
        require(member.isfile() and 0<member.size<=32*1024*1024)
        data=source.extractfile(member).read()
    require(len(data)==member.size and sha(go.read_bytes())==sha(data))
    return dict(archive_sha256=SDK_ARCHIVE_SHA,archive_size=SDK_ARCHIVE_SIZE,go_binary_sha256=sha(data))


def module_files(name,version,deps):
    stem=name.rsplit("/",1)[1]
    mod=f"module {name}\n\ngo 1.24.0\n"
    code=f'package {stem}\n\nconst Value = "{version}"\n'
    if deps:
        require(len(deps)==1)
        dep,pin=next(iter(deps.items()))
        dep_stem=dep.rsplit("/",1)[1]
        mod+=f"\nrequire {dep} {pin}\n"
        code=f'package {stem}\nimport "{dep}"\nconst Value = "{version}"\nvar _ = {dep_stem}.Value\n'
    return {"go.mod":mod.encode(),stem+".go":code.encode()}


def archive_bytes(name,version,files):
    buf=io.BytesIO()
    with zipfile.ZipFile(buf,"w") as out:
        for path,data in sorted(files.items()):
            info=zipfile.ZipInfo(f"{name}@{version}/{path}",(2020,1,1,0,0,0))
            info.compress_type=zipfile.ZIP_DEFLATED
            out.writestr(info,data)
    return buf.getvalue()


def evidence(name,version,files):
    packed=archive_bytes(name,version,files)
    full={f"{name}@{version}/{path}":data for path,data in files.items()}
    return dict(module=name,version=version,dependencies=GRAPH[name,version],
                zip_sum=hash1(full),mod_sum=hash1({"go.mod":files["go.mod"]}),
                archive_sha256=sha(packed),archive_size=len(packed),
                files_base64={path:base64.b64encode(data).decode() for path,data in sorted(files.items())})


def proxy(root):
    path=root/"proxy"
    modules={}
    for (name,version),deps in GRAPH.items():
        files=module_files(name,version,deps)
        dest=path/name/"@v"
        dest.mkdir(parents=True,exist_ok=True)
        (dest/(version+".mod")).write_bytes(files["go.mod"])
        (dest/(version+".zip")).write_bytes(archive_bytes(name,version,files))
        (dest/(version+".info")).write_text(json.dumps(dict(Version=version,Time="2020-01-01T00:00:00Z")))
        modules.setdefault(name,[]).append(version)
    for name,versions in modules.items():
        (path/name/"@v"/"list").write_text("\n".join(sorted(versions))+"\n")
    return path


def project(direct, indirect=None):
    result=("module example.invalid/project\n\ngo 1.24.0\n\nrequire (\n"
            f"\t{ALPHA} {direct}\n\t{KEEP} {OLD}\n\t{TOP} {direct}\n)\n")
    if indirect:
        result+=f"\nrequire {MIDDLE} {indirect} // indirect\n"
    return result


def expected_sums(keys, receipts):
    lines=[]
    for name,version in sorted(keys):
        entry=receipts[name,version]
        lines.extend((f"{name} {version} {entry['zip_sum']}\n",f"{name} {version}/go.mod {entry['mod_sum']}\n"))
    return "".join(lines)


def observe(root,go,local_proxy,label,manifest,sums,selected,receipts):
    work=root/("project-"+label)
    work.mkdir()
    (work/"go.mod").write_text(manifest)
    (work/"project.go").write_text(APP)
    if sums is not None:
        (work/"go.sum").write_text(sums)
    env=env_for(root,label,go,local_proxy)
    result=dict(phase=label,complete=False)
    def run(stage,*args):
        try:
            proc=subprocess.run([go,*args],cwd=work,env=env,capture_output=True,check=True,timeout=45)
            return proc.stdout
        except subprocess.CalledProcessError as exc:
            result.update(hold="fixed_go_ordinary_stage_unverified",stage=stage,status=exc.returncode)
        except subprocess.TimeoutExpired:
            result.update(hold="fixed_go_ordinary_stage_unverified",stage=stage,status="timeout")
        return None
    if run("default_get","get","-t","./...") is None:
        return result
    mod=(work/"go.mod").read_text(); lock=(work/"go.sum").read_text()
    result.update(mod=mod,sums=lock,mod_sha256=sha(mod.encode()),sums_sha256=sha(lock.encode()))
    if (work/"project.go").read_bytes()!=APP.encode():
        result.update(hold="ordinary_fixture_source_changed")
        return result
    listed=run("readonly_module_list","list","-mod=readonly","-m","all")
    if listed is None:return result
    result["module_list"]=listed.decode()
    downloads={}
    for name,version in selected:
        response=run("metadata_download","mod","download","-json",f"{name}@{version}")
        if response is None:return result
        doc=load(response)
        witness=receipts[name,version]
        # Never retain host cache paths from Go's JSON output.
        downloads[name]=dict(version=doc.get("Version"),zip_sum=doc.get("Sum"),mod_sum=doc.get("GoModSum"))
        if downloads[name]!={"version":version,"zip_sum":witness["zip_sum"],"mod_sum":witness["mod_sum"]}:
            result.update(hold="ordinary_module_checksum_mismatch")
            return result
    result["downloads"]=downloads
    verified=run("verify_module_metadata","mod","verify")
    if verified is None:return result
    if verified.strip()!=b"all modules verified" or (work/"go.mod").read_text()!=mod or (work/"go.sum").read_text()!=lock:
        result.update(hold="ordinary_readonly_or_verify_mismatch")
        return result
    result["complete"]=True
    return result


def capture(root,go,archive):
    identity=sdk_identity(go,archive)
    local_proxy=proxy(root)
    pinned_env=env_for(root,"version",go,local_proxy)
    version=subprocess.run([go,"version"],env=pinned_env,cwd=root,capture_output=True,check=True,timeout=20).stdout
    require(version.strip()==f"go version {SDK} linux/amd64".encode())
    receipts={(name,version):evidence(name,version,module_files(name,version,deps)) for (name,version),deps in GRAPH.items()}
    result=dict(identity=identity,sdk=SDK,scope="synthetic-file-proxy-go-module-mvs-grouped",
                source_validation=False,native_verification=False,local_lifecycle=False,remote_stage=False,
                whole_original_project=False,receipts=list(receipts.values()))
    old_set=((ALPHA,OLD),(KEEP,OLD),(MIDDLE,OLD),(TOP,OLD))
    new_set=((ALPHA,NEW),(KEEP,OLD),(MIDDLE,HIGHEST),(TOP,NEW))
    old=observe(root,go,local_proxy,"old",project(OLD),None,old_set,receipts)
    result["old"]=old
    if not old["complete"]:return result
    expected_old=project(OLD,OLD)
    if old["mod"]!=expected_old or old["sums"]!=expected_sums(old_set,receipts):
        result["hold"]="unsupported_actual_old_mvs_source_shape"
        return result
    edited=old["mod"].replace(f"{ALPHA} {OLD}",f"{ALPHA} {NEW}").replace(f"{TOP} {OLD}",f"{TOP} {NEW}")
    new=observe(root,go,local_proxy,"new",edited,old["sums"],new_set,receipts)
    result["new"]=new
    if not new["complete"]:return result
    expected_new=project(NEW,HIGHEST)
    expected_list=lambda keys:"example.invalid/project\n"+"".join(f"{name} {version}\n" for name,version in keys)
    # Source capture must distinguish the ordinary history of the selected
    # maximum from any metadata actually read for the lower new minimum.
    # Accept only byte-exact precomputed forms and retain the observed form;
    # unknown histories are not silently normalized or guessed.
    selected_history=set(old_set)|set(new_set)
    minimum_full=expected_sums(selected_history|{(MIDDLE,NEW)},receipts)
    lower=receipts[MIDDLE,NEW]
    minimum_mod=minimum_full.replace(f"{MIDDLE} {NEW} {lower['zip_sum']}\n", "")
    histories={"selected_only":expected_sums(selected_history,receipts),
               "lower_minimum_metadata_only":minimum_mod,
               "lower_minimum_module_and_metadata":minimum_full}
    shape=next((label for label,body in histories.items() if new["sums"]==body),None)
    if (new["mod"]!=expected_new or shape is None
        or old["module_list"]!=expected_list(old_set) or new["module_list"]!=expected_list(new_set)):
        result["hold"]="unsupported_actual_new_mvs_source_shape"
        return result
    repeated=observe(root,go,local_proxy,"repeat",new["mod"],new["sums"],new_set,receipts)
    result["repeat"]=repeated
    if not repeated["complete"] or any(repeated[k]!=new[k] for k in ("mod","sums","module_list")):
        result["hold"]="ordinary_mvs_repeat_unverified"
        return result
    result.update(source_validation=True,reference_pairs=2,repeat_pairs=1,checksum_history_shape=shape,
                  selected_modules_before=[list(x) for x in old_set],selected_modules_after=[list(x) for x in new_set],
                  selected_direct=[ALPHA,TOP],retained_direct=[KEEP])
    return result


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--go",type=Path,required=True)
    parser.add_argument("--sdk-archive",type=Path,required=True)
    args=parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="renovo-go-mvs-grouped-source-") as directory:
        result=capture(Path(directory),args.go.resolve(strict=True),args.sdk_archive.resolve(strict=True))
    print(json.dumps(result,sort_keys=True))
    if not result["source_validation"]:raise SystemExit(1)


if __name__=="__main__":
    main()
