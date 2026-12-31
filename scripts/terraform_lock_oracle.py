"""Pin Terraform filesystem-mirror h1 locks with inert synthetic provider ZIPs only."""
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

SDK = "1.17.3"
NAMESPACE = "fixture"
REGISTRY = "registry.terraform.io/"
ALPHA, BETA = "fixture/alpha", "fixture/beta"
LINUX = ["linux_amd64", "linux_arm64"]
MIXED = ["linux_amd64", "linux_arm64", "windows_amd64"]
BASE = "a" * 40
HEADER = '# This file is maintained automatically by "terraform init".\n# Manual edits may be lost in future updates.\n\n'
CAPTURE = Path(__file__).resolve().parents[1] / "tests/support/terraform_mirror_lock.json"
BAD = b"renovo: invalid or unsupported Terraform mirror lock transaction\n"


def hash1(files):
    lines = b"".join(hashlib.sha256(files[path]).hexdigest().encode() + b"  " + path.encode() + b"\n"
                     for path in sorted(files))
    return "h1:" + base64.b64encode(hashlib.sha256(lines).digest()).decode()


def provider_files(package, version, platform):
    provider = package.rsplit("/", 1)[1]
    suffix = ".exe" if platform.startswith("windows_") else ""
    # Two reviewed Linux versions intentionally have identical package
    # contents for both platforms; Terraform deduplicates their h1 rows.
    identity = "identical" if provider == "alpha" and version in ("1.2.0", "1.3.0") else platform
    return {f"terraform-provider-{provider}_v{version}_x5{suffix}":
                f"INERT fixture {provider} {version} {identity}\n".encode(),
            "LICENSE.txt": b"synthetic fixture\n"}


def archive(files):
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w") as packed:
        for path, data in sorted(files.items()):
            entry = zipfile.ZipInfo(path, (2020, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_STORED
            entry.create_system = 3
            entry.external_attr = 0o100644 << 16
            packed.writestr(entry, data)
    return buffer.getvalue()


def receipt(package, version, platform, files=None):
    files = provider_files(package, version, platform) if files is None else files
    packed = archive(files)
    return dict(package=package, version=version, platform=platform,
                content_hash=hash1(files), zip_sha256=hashlib.sha256(packed).hexdigest(),
                zip_base64=base64.b64encode(packed).decode(),
                files_base64={path: base64.b64encode(data).decode() for path, data in sorted(files.items())})


def project(alpha, beta, *, qualified=False, cli=False):
    registry = REGISTRY if qualified else ""
    constraint = f'  required_version = "{SDK}"\n' if cli else ""
    return f'''terraform {{
{constraint}  required_providers {{
    alpha = {{
      source  = "{registry}{ALPHA}"
      version = "{alpha}"
    }}
    beta = {{
      source  = "{registry}{BETA}"
      version = "{beta}"
    }}
  }}
}}
'''


def lock(alpha, beta, platforms):
    blocks = []
    for package, version in ((ALPHA, alpha), (BETA, beta)):
        hashes = sorted({receipt(package, version, platform)["content_hash"] for platform in platforms})
        body = "".join(f'    "{digest}",\n' for digest in hashes)
        blocks.append(f'provider "{REGISTRY}{package}" {{\n'
                      f'  version     = "{version}"\n  constraints = "{version}"\n'
                      f'  hashes = [\n{body}  ]\n}}\n')
    return HEADER + "\n".join(blocks)


def cases():
    scenarios = [
        ("two-linux-platforms", "", "1.0.0", "2.0.0", "1.1.0", "2.0.0", LINUX, False, False),
        ("nested-qualified-both", "service/", "1.0.0", "2.0.0", "1.1.0", "2.1.0", MIXED, True, True),
        ("deduplicated-h1", "", "1.2.0", "2.0.0", "1.3.0", "2.0.0", LINUX, False, False),
    ]
    for label, prefix, alpha, beta, target_a, target_b, platforms, qualified, cli in scenarios:
        manifest, lockfile = prefix + "main.tf", prefix + ".terraform.lock.hcl"
        files = {manifest: project(alpha, beta, qualified=qualified, cli=cli),
                 lockfile: lock(alpha, beta, platforms)}
        expected = {manifest: project(target_a, target_b, qualified=qualified, cli=cli),
                    lockfile: lock(target_a, target_b, platforms)}
        trusted = [receipt(package, version, platform)
                   for package, version in ((ALPHA, alpha), (BETA, beta)) for platform in platforms]
        updates = []
        for package, old, new in ((ALPHA, alpha, target_a), (BETA, beta, target_b)):
            if old == new:
                continue
            updates.append(dict(dep=dict(manager="terraform", datasource="terraform-provider",
                                         file=manifest, name=package, current=old), next=new))
            trusted.extend(receipt(package, new, platform) for platform in platforms)
        payload = dict(revision=BASE, group=dict(name="mirror", updates=updates), files=files,
                       platforms=platforms, trusted=trusted)
        yield dict(name=label, manifest=manifest, lock=lockfile, payload=payload, expected=expected)


def bad_evidence():
    base = provider_files(ALPHA, "1.1.0", "linux_amd64")
    wrong = {"terraform-provider-alpha_v1.0.0_x5": b"wrong identity",
             "LICENSE.txt": b"synthetic"}
    alias = dict(base, **{"license.txt": b"ambiguous"})
    unsafe = dict(base, **{"../outside": b"unsafe"})
    missing = {"LICENSE.txt": b"no provider"}
    return [receipt(ALPHA, "1.1.0", "linux_amd64", files) for files in (wrong, alias, unsafe, missing)]


def fixture_document():
    return dict(cases=list(cases()), bad_evidence=bad_evidence())


def write_mirror(root):
    mirror = root / "mirror"
    for package, versions in ((ALPHA, ("1.0.0", "1.1.0", "1.2.0", "1.3.0")),
                              (BETA, ("2.0.0", "2.1.0"))):
        directory = mirror / REGISTRY.strip("/") / package
        directory.mkdir(parents=True)
        name = package.rsplit("/", 1)[1]
        for version in versions:
            for platform in MIXED:
                (directory / f"terraform-provider-{name}_{version}_{platform}.zip").write_bytes(
                    archive(provider_files(package, version, platform)))
    config = root / "terraform.rc"
    config.write_text(f'disable_checkpoint = true\nprovider_installation {{\n'
                      f' filesystem_mirror {{ path = "{mirror}"\n'
                      f' include = ["{REGISTRY}{NAMESPACE}/*"] }}\n}}\n')
    return mirror, config


def observe(root, terraform, mirror, config, label, manifest, platforms, existing=None):
    work = root / label
    work.mkdir()
    home = work / "home"
    home.mkdir()
    env = dict(HOME=str(home), PATH="/usr/bin:/bin", TF_CLI_CONFIG_FILE=str(config),
               TF_IN_AUTOMATION="1", TF_INPUT="0", CHECKPOINT_DISABLE="1",
               TF_DATA_DIR=str(work / "tfdata"))
    (work / "main.tf").write_bytes(manifest.encode())
    lockfile = work / ".terraform.lock.hcl"
    if existing is not None:
        lockfile.write_bytes(existing.encode())
    arguments = [terraform, "providers", "lock", f"-fs-mirror={mirror}",
                 *[f"-platform={platform}" for platform in platforms], "-no-color"]
    result = subprocess.run(arguments, cwd=work, env=env, capture_output=True,
                            check=True, timeout=45)
    require(not result.stderr)
    observed = lockfile.read_bytes().decode()
    require((work / "main.tf").read_bytes() == manifest.encode())
    # The same local-only provider mirror must accept the resulting lock
    # without changing it. It does not run init/plan/apply or any provider.
    subprocess.run(arguments, cwd=work, env=env, capture_output=True, check=True, timeout=45)
    require(lockfile.read_bytes().decode() == observed)
    if existing is not None:
        require(observed == existing)
    return observed


def branch_replay(root,terraform,mirror,config,binary,case,index,*,reviewed_stage=False,reviewed_restore=False):
    repo=root/("branch-"+case["name"])
    repo.mkdir()
    git_env=dict(PATH=os.environ["PATH"],GIT_CONFIG_NOSYSTEM="1",
                 GIT_CONFIG_GLOBAL=os.devnull,GIT_TERMINAL_PROMPT="0")
    def git_bytes(*args):
        out=subprocess.run(["git","-c","user.name=Fixture","-c","user.email=fixture@example.invalid",
                            "-c","commit.gpgSign=false",*args],cwd=repo,env=git_env,
                           capture_output=True,check=True,timeout=30)
        return out.stdout
    def git(*args):
        return git_bytes(*args).decode().strip()
    def write(path,raw):
        dest=repo/path
        dest.parent.mkdir(parents=True,exist_ok=True)
        dest.write_bytes(raw.encode())
    def native(args,body=None,hold=None):
        out=subprocess.run([binary,*args],cwd=repo,env={"PATH":os.environ["PATH"]},
                           input=json.dumps(body).encode() if body is not None else b"",
                           capture_output=True,timeout=30)
        if hold:
            require(out.returncode==1 and out.stderr==hold and not out.stdout)
            return None
        require(not out.returncode and not out.stderr)
        return load(out.stdout)
    git("init","-q","-b","main","--object-format="+("sha1" if index%2==0 else "sha256"))
    request=deepcopy(case["payload"])
    manifest,lockfile=case["manifest"],case["lock"]
    for path,raw in request["files"].items():
        write(path,raw)
    write("README.md","base\n")
    write("notes.txt","base\n")
    git("add",".")
    git("commit","-qm","independent mirror original")
    base=git("rev-parse","HEAD")
    request["revision"]=base
    write(manifest,"dirty mirror manifest\n")
    write(lockfile,"dirty mirror lock\n")
    write("README.md","dirty readme\n")
    write("notes.txt","staged note\n")
    git("add","notes.txt")
    status,index_tree=git("status","--porcelain"),git("write-tree")
    first=native(["branch-terraform-provider-lock","mirror",base],request)
    require(first["created"] is True)
    commit=first["commit"]
    tree=git("rev-parse",commit+"^{tree}")
    require(git("rev-parse",commit+"^")==base and first["branch"]==f"renovo/{base}/{tree}")
    require(set(git("diff","--name-only",base,commit).splitlines())=={manifest,lockfile})
    candidate={path:git_bytes("show",f"{commit}:{path}").decode() for path in [manifest,lockfile]}
    require(candidate==case["expected"])
    repeated=native(["branch-terraform-provider-lock","mirror",base],request)
    require(repeated["created"] is False and repeated["commit"]==commit)
    # Independently replay only the provider-lock command on the exact
    # committed bytes, against the inert mirror and complete platform set.
    # No provider executable, Terraform init/plan/apply or remote operation.
    require(observe(root,terraform,mirror,config,case["name"]+"-branch-verified",
                    candidate[manifest],request["platforms"],existing=candidate[lockfile])==candidate[lockfile])
    reviewed=["stage-check-terraform-provider-lock","mirror",base,tree,commit]
    recover=["restore-terraform-provider-lock","mirror",base,tree,commit]
    stage_receipt=dict(files=2,tree=tree,commit=commit,revision=base,reviewed_only=True,remote_stage=False)
    if reviewed_stage:
        refs=git("show-ref")
        require(native(reviewed,request)==stage_receipt and git("show-ref")==refs)
    if reviewed_restore:
        native(recover,request,hold=b"renovo: Terraform mirror restoration failed\n")
    native(["stage-check",base,tree,commit],hold=b"renovo: remote state differs from approval\n")
    require(native(["withdraw-local",base,tree,commit])["restored"] is False)
    if reviewed_stage:
        native(reviewed,request,hold=b"renovo: Terraform mirror reviewed local stage check failed\n")
    native(["restore-local",base,tree,commit],hold=b"renovo: Terraform provider lock verification required\n")
    require(git("rev-parse",f"refs/renovo/recovery/{base}/{tree}")==commit)
    native(["branch-terraform-provider-lock","mirror",base],request,hold=b"renovo: Terraform mirror branch publication failed\n")
    if reviewed_restore:
        require(native(recover,request)==dict(restored=True,commit=commit))
        if reviewed_stage:
            require(native(reviewed,request)==stage_receipt)
        native(["stage-check",base,tree,commit],hold=b"renovo: remote state differs from approval\n")
        repeated=native(["branch-terraform-provider-lock","mirror",base],request)
        require(repeated["created"] is False and repeated["commit"]==commit)
        native(recover,request,hold=b"renovo: Terraform mirror restoration failed\n")
    require(git("status","--porcelain")==status and git("write-tree")==index_tree
            and git("rev-parse","HEAD")==base)


def replay(root, terraform, binary=None, *, branch=False, reviewed_stage=False, reviewed_restore=False):
    require(not (reviewed_stage or reviewed_restore) or branch)
    version = subprocess.run([terraform, "version", "-json"], cwd=root,
                             env=dict(HOME=str(root), CHECKPOINT_DISABLE="1", TF_IN_AUTOMATION="1"),
                             capture_output=True, check=True, timeout=20)
    require(load(version.stdout)["terraform_version"] == SDK)
    mirror, config = write_mirror(root)
    fixtures = list(cases())
    for case in fixtures:
        request, expected = case["payload"], case["expected"]
        manifest, lockfile = case["manifest"], case["lock"]
        before = observe(root, terraform, mirror, config, case["name"] + "-old",
                         request["files"][manifest], request["platforms"])
        after = observe(root, terraform, mirror, config, case["name"] + "-new",
                        expected[manifest], request["platforms"])
        require(before == request["files"][lockfile] and after == expected[lockfile])
    first = fixtures[0]
    incomplete = observe(root, terraform, mirror, config, "single-platform",
                         first["payload"]["files"][first["manifest"]], ["linux_amd64"])
    require(incomplete == lock("1.0.0", "2.0.0", ["linux_amd64"])
            and incomplete != first["payload"]["files"][first["lock"]])
    metrics = dict(sdk=SDK, independent_locks=7, repeat_refs=7, incomplete_platform_control=1)
    if binary is None:
        return metrics

    def native(args, payload, hold=None):
        out = subprocess.run([binary, *args], cwd=root, env={}, capture_output=True,
                             input=json.dumps(payload).encode(), timeout=30)
        if hold:
            require(out.returncode == 1 and out.stderr == hold and not out.stdout)
            return None
        require(not out.returncode and not out.stderr)
        return load(out.stdout)

    for index,case in enumerate(fixtures):
        request, expected = case["payload"], case["expected"]
        manifest, lockfile = case["manifest"], case["lock"]
        releases = {}
        for row in request["trusted"]:
            values = releases.setdefault(f'terraform-provider:{row["package"]}', set())
            values.add(row["version"])
        releases = {key: sorted(values) for key, values in releases.items()}
        releases["github-releases:hashicorp/terraform"] = [SDK]
        snapshot = dict(files=request["files"], config="{groupName:'mirror'}", releases=releases)
        # Planning with a matching provider lock continues to hold. A
        # separately reviewed group can be obtained from a manifest-only
        # inspection, not from a publication approval.
        native(["plan"], snapshot, hold=b"renovo: Terraform provider lock verification required\n")
        plan = native(["plan"], dict(snapshot, files={manifest: request["files"][manifest]}))
        group, = plan["groups"]
        actual = [update for job in group["jobs"] for update in job["updates"]]
        require(actual == request["group"]["updates"])
        proposal = native(["verify-terraform-provider-lock", "mirror", BASE], request)
        require(proposal == expected)
        require(observe(root, terraform, mirror, config, case["name"] + "-native",
                        proposal[manifest], request["platforms"], existing=proposal[lockfile]) == proposal[lockfile])
        require(not native(["plan"], dict(snapshot, files=proposal))["groups"])
        native(["verify-terraform-provider-lock", "mirror", BASE],
               dict(request, files=proposal), hold=BAD)
        if branch:
            branch_replay(root,terraform,mirror,config,binary,case,index,
                          reviewed_stage=reviewed_stage,reviewed_restore=reviewed_restore)
    invalid = deepcopy(first["payload"])
    invalid["files"][first["lock"]] = incomplete
    native(["verify-terraform-provider-lock", "mirror", BASE], invalid, hold=BAD)
    metrics.update(native_byte_matches=3, native_repeat_verified=3, ordinary_holds=3,
                   empty_replans=3, stale_holds=3, incomplete_platform_hold=1)
    if branch:
        native(["branch-terraform-provider-lock","mirror",BASE],invalid,hold=BAD)
        metrics.update(reviewed_local_branches=3,branch_exact_pairs=3,branch_repeat_verified=3,
                       same_commit_retries=3,generic_stage_holds=3,withdrawals=3,generic_restore_holds=3,
                       withdrawn_republish_holds=3,incomplete_platform_branch_hold=1)
    if reviewed_stage:
        metrics.update(reviewed_mirror_stage_checks=3,withdrawn_reviewed_mirror_stage_holds=3)
    if reviewed_restore:
        metrics.update(reviewed_mirror_restores=3,restored_generic_mirror_stage_holds=3,
                       restored_mirror_commit_retries=3,live_mirror_restore_holds=6)
        if reviewed_stage:
            metrics.update(restored_reviewed_mirror_stage_checks=3)
    return metrics


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--terraform", type=Path, required=True)
    parser.add_argument("--binary", type=Path)
    parser.add_argument("--branch",action="store_true",help="also compare explicit reviewed local provider branches")
    parser.add_argument("--stage-check",action="store_true",help="also compare explicit reviewed local mirror inspection (requires --branch)")
    parser.add_argument("--restore",action="store_true",help="also compare exact reviewed local mirror restoration (requires --branch)")
    args = parser.parse_args()
    if (args.stage_check or args.restore) and not args.branch:
        parser.error("--stage-check or --restore requires --branch")
    if args.branch and args.binary is None:
        parser.error("--branch requires --binary")
    try:
        require(load(CAPTURE.read_bytes()) == fixture_document())
        with tempfile.TemporaryDirectory() as directory:
            result = replay(Path(directory), args.terraform.resolve(strict=True),
                            args.binary.resolve(strict=True) if args.binary else None, branch=args.branch,
                            reviewed_stage=args.stage_check,reviewed_restore=args.restore)
        print(json.dumps(result, sort_keys=True))
    except (OSError, KeyError, TypeError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "Terraform mirror lock replay failed\n")


if __name__ == "__main__":
    main()
