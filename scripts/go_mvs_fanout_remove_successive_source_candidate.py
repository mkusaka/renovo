"""Fixed existing Go SDK ordinary subsequent Go fanout after retained terminal requirement removal source witness; local inert files only."""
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
OTHER="example.invalid/other"
APP=('package project\nimport ("example.invalid/top";"example.invalid/keep")\n'
     'var _ = top.Value\nvar _ = keep.Value\n')
NEXT="v1.2.0"
GRAPH={(TOP,OLD):{MIDDLE:OLD,OTHER:OLD},(TOP,NEW):{MIDDLE:OLD},
       (KEEP,OLD):{MIDDLE:OLD},(MIDDLE,OLD):{},
       (OTHER,OLD):{},(TOP,NEXT):{MIDDLE:NEW},(MIDDLE,NEW):{}}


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
        require(1<=len(deps)<=2)
        ordered=sorted(deps.items())
        if len(ordered)==1:
            dep,pin=ordered[0]
            mod+=f"\nrequire {dep} {pin}\n"
        else:
            mod+="\nrequire (\n"+"".join(f"\t{dep} {pin}\n" for dep,pin in ordered)+")\n"
        code=f'package {stem}\nimport ('+";".join(json.dumps(dep) for dep,_ in ordered)+f')\nconst Value = "{version}"\n'
        code+="".join(f"var _ = {dep.rsplit('/',1)[1]}.Value\n" for dep,_ in ordered)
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


def project(top, indirect=False, retained=True):
    result=("module example.invalid/project\n\ngo 1.24.0\n\nrequire (\n"
            f"\t{KEEP} {OLD}\n\t{TOP} {top}\n)\n")
    if indirect:
        if retained:
            result+=f"\nrequire (\n\t{MIDDLE} {NEW if top==NEXT else OLD} // indirect\n\t{OTHER} {OLD} // indirect\n)\n"
        else:
            result+=f"\nrequire {MIDDLE} {NEW if top==NEXT else OLD} // indirect\n"
    return result


def expected_list(keys):
    return "example.invalid/project\n"+"".join(f"{name} {version}\n" for name,version in keys)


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
    # For new/repeat, independently declared ordinary retained vs removed
    # root alternatives determine the exact selected roster before querying
    # any module metadata. No querying a discarded leaf as selected.
    matched=next((keys for keys in selected if result["module_list"]==expected_list(keys)),None)
    if matched is None:
        result.update(hold="unsupported_actual_terminal_removal_module_list")
        return result
    downloads={}
    selected=matched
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
    previous=(Path(__file__).resolve().parents[1]/"fixtures/go-mvs-fanout-remove-sdk-1.27.5.reference.json").read_bytes()
    previous_sha="869256d5db0e7cac04b6e5da5191562a69a749d60326438b9c78d16a55325b78"
    require(sha(previous)==previous_sha)
    predecessor=load(previous)
    require(predecessor["source_validation"] is True and predecessor["terminal_removal_shape"]=="retained_explicit_indirect")
    identity=sdk_identity(go,archive)
    require(identity==predecessor["identity"])
    local_proxy=proxy(root)
    pinned_env=env_for(root,"version",go,local_proxy)
    version=subprocess.run([go,"version"],env=pinned_env,cwd=root,capture_output=True,check=True,timeout=20).stdout
    require(version.strip()==f"go version {SDK} linux/amd64".encode())
    receipts={(name,version):evidence(name,version,module_files(name,version,deps)) for (name,version),deps in GRAPH.items()}
    result=dict(identity=identity,sdk=SDK,scope="synthetic-file-proxy-go-module-mvs-fanout-remove-successive",
                source_validation=False,native_verification=False,local_lifecycle=False,remote_stage=False,
                whole_original_project=False,receipts=list(receipts.values()))
    prior_initial=((KEEP,OLD),(MIDDLE,OLD),(OTHER,OLD),(TOP,OLD))
    old_set=((KEEP,OLD),(MIDDLE,OLD),(OTHER,OLD),(TOP,NEW))
    retained=((KEEP,OLD),(MIDDLE,NEW),(OTHER,OLD),(TOP,NEXT))
    removed=((KEEP,OLD),(MIDDLE,NEW),(TOP,NEXT))
    prior_receipts=[r for key,r in receipts.items() if key not in {(TOP,NEXT),(MIDDLE,NEW)}]
    require(prior_receipts==predecessor["receipts"])
    old_history=set(prior_initial)|set(old_set)
    require(predecessor["new"]["mod"]==project(NEW,True,True))
    require(predecessor["new"]["sums"]==expected_sums(old_history,receipts))
    old=observe(root,go,local_proxy,"old",predecessor["new"]["mod"],predecessor["new"]["sums"],(old_set,),receipts)
    result["old"]=old
    if not old["complete"]:return result
    if old["mod"]!=project(NEW,True,True) or old["sums"]!=expected_sums(old_history,receipts):
        result["hold"]="unsupported_actual_successive_removal_old_shape"
        return result
    edited=old["mod"].replace(f"{TOP} {NEW}",f"{TOP} {NEXT}")
    new=observe(root,go,local_proxy,"new",edited,old["sums"],(retained,removed),receipts)
    result["new"]=new
    if not new["complete"]:return result
    shape=None
    candidate=None
    for label,keys,keep in (("retained_explicit_indirect",retained,True),("removed_indirect",removed,False)):
        if new["mod"]==project(NEXT,True,keep) and new["module_list"]==expected_list(keys) and new["sums"]==expected_sums(old_history|set(keys),receipts):
            shape=label;candidate=keys
            break
    if shape is None:
        result["hold"]="unsupported_actual_successive_removal_new_shape"
        return result
    repeated=observe(root,go,local_proxy,"repeat",new["mod"],new["sums"],(candidate,),receipts)
    result["repeat"]=repeated
    if not repeated["complete"] or any(repeated[k]!=new[k] for k in ("mod","sums","module_list")):
        result["hold"]="ordinary_successive_removal_repeat_unverified"
        return result
    result.update(source_validation=True,reference_pairs=2,repeat_pairs=1,terminal_removal_shape=shape,
                  previous_capture_sha256=previous_sha,
                  selected_modules_before=[list(x) for x in old_set],selected_modules_after=[list(x) for x in candidate],
                  old_history_rows=len(old["sums"].splitlines()),new_history_rows=len(new["sums"].splitlines()),
                  transaction_receipts=[list(x) for x in sorted(set(old_set)|set(candidate))])
    return result


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--go",type=Path,required=True)
    parser.add_argument("--sdk-archive",type=Path,required=True)
    args=parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="renovo-go-mvs-fanout-remove-successive-source-") as directory:
        result=capture(Path(directory),args.go.resolve(strict=True),args.sdk_archive.resolve(strict=True))
    print(json.dumps(result,sort_keys=True))
    if not result["source_validation"]:raise SystemExit(1)


if __name__=="__main__":
    main()
