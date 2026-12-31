"""Actual fixed Ruby/Bundler witness via the preloaded existing CI image.

No image pull, host bind, install, package build, credential or network.
Execution remains unavailable until a rootless Podman CI host runs this.
"""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import selectors
import subprocess
import time
import uuid

PIN = "docker.io/library/ruby@sha256:1af92319c7301866eddd99a7d43750d64afa1f2b96d9a4cb45167d759e865a85"
PODMAN = "/usr/bin/podman"
MAX_OUTPUT = 512 * 1024
CURRENT_STAGE = "wrapper_start"
RUBY_STAGES = {"runtime_preflight", "metadata_archive_assembly", "metadata_archive_verify",
               "bundler_version", "ruby_fixture"} | {
    f"{mode}_{phase}" for mode in ("paired", "maintenance") for phase in
    ("before_lock", "before_observe", "stale_lock", "after_lock", "after_observe", "repeat_lock")}
RUBY_REASONS = {
    "uid", "home", "caps", "nnp", "net", "root", "tmp", "env", "ruby_exception",
    "archive_name", "archive_version", "bundler_version", "unexpected_gem_content", "unexpected_output_size",
    "lock_section_missing", "lock_format", "installed_gems", "specs", "requirements",
    "archive_checksums", "old_manifest", "stale_manifest", "unchanged_lock",
    "target_manifest", "repeat_bytes", "repeat_manifest", "fixture_failure",
    "bundle_option_unsupported", "local_cache_unavailable", "frozen_lock_behavior",
    "checksum_reported", "fixture_write_unavailable", "metadata_archive_unavailable",
    "offline_source_unavailable", "bundle_lock_failed",
}


class FixtureFailure(Exception):
    def __init__(self, stage, reason, status=1, version=None):
        self.report = {"fixture_failure_stage": stage, "fixture_failure_reason": reason,
                       "fixture_failure_status": status if type(status) is int and 1 <= status <= 255 else 1}
        if type(version) is str and re.fullmatch(r"[0-9]{1,4}\.[0-9]{1,4}\.[0-9]{1,4}",version):
            self.report["fixture_bundler_version"] = version


def stage(value):
    global CURRENT_STAGE
    CURRENT_STAGE = value


def runtime_failure(stdout, status):
    if len(stdout) <= 4096:
        try:
            row = json.loads(stdout)
            fields = {"fixture_failure_stage", "fixture_failure_reason", "fixture_failure_status"}
            if (type(row) is dict and set(row) in (fields, fields | {"fixture_bundler_version"})
                    and type(row["fixture_failure_stage"]) is str and row["fixture_failure_stage"] in RUBY_STAGES
                    and type(row["fixture_failure_reason"]) is str and row["fixture_failure_reason"] in RUBY_REASONS
                    and type(row["fixture_failure_status"]) is int
                    and row["fixture_failure_status"] == status):
                return FixtureFailure(row["fixture_failure_stage"], row["fixture_failure_reason"], status,
                                      row.get("fixture_bundler_version"))
        except (ValueError, TypeError):
            pass
    return FixtureFailure("isolated_runtime", "unclassified", status)


def checked(condition, message):
    if not condition:
        raise RuntimeError(message)


def bounded(args, env, timeout=15, data=None):
    """Bound fixed diagnostic stdout/stderr before decoding or logging."""
    if data is not None:
        checked(len(data) <= MAX_OUTPUT, "oversized local request")
    proc = subprocess.Popen(args, cwd="/", env=env, stdin=subprocess.DEVNULL if data is None else subprocess.PIPE,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    pending = memoryview(data or b"")
    buffers = {"stdout": bytearray(), "stderr": bytearray()}
    deadline = time.monotonic() + timeout
    try:
        with selectors.DefaultSelector() as selector:
            for label in buffers:
                stream = getattr(proc, label)
                os.set_blocking(stream.fileno(), False)
                selector.register(stream, selectors.EVENT_READ, label)
            if proc.stdin is not None:
                if len(pending):
                    os.set_blocking(proc.stdin.fileno(), False)
                    selector.register(proc.stdin, selectors.EVENT_WRITE, "stdin")
                else:
                    proc.stdin.close()
            while selector.get_map():
                remaining = deadline - time.monotonic()
                checked(remaining > 0, "fixed fixture timed out")
                for key, _ in selector.select(min(remaining, 0.25)):
                    if key.data == "stdin":
                        try:
                            written = os.write(key.fileobj.fileno(), pending[:65536])
                            pending = pending[written:]
                        except BlockingIOError:
                            continue
                        except BrokenPipeError:
                            pending = memoryview(b"")
                        if not pending:
                            selector.unregister(key.fileobj)
                            key.fileobj.close()
                        continue
                    try:
                        chunk = os.read(key.fileobj.fileno(), 65536)
                    except BlockingIOError:
                        continue
                    if not chunk:
                        selector.unregister(key.fileobj)
                        continue
                    buffers[key.data].extend(chunk)
                    checked(sum(map(len,buffers.values())) <= MAX_OUTPUT, "fixture output exceeded limit")
        status = proc.wait(timeout=max(deadline-time.monotonic(),0.1))
        return status, bytes(buffers["stdout"]), bytes(buffers["stderr"])
    finally:
        if proc.poll() is None:
            proc.kill()
            proc.wait(timeout=5)
        if proc.stdin is not None and not proc.stdin.closed:
            proc.stdin.close()
        proc.stdout.close()
        proc.stderr.close()


def podman_env():
    env={"PATH":"/usr/bin:/bin"}
    for key in ("HOME","XDG_RUNTIME_DIR"):
        if key in os.environ:
            env[key]=os.environ[key]
    return env


def check_inspected_image(status, raw, expected):
    # Podman CLI/formatted output can spell the same content ID as bare
    # lowercase hex or sha256:<hex>. Compare the full identity, not the
    # spelling, for both required local inspections.
    if status != 0:
        raise FixtureFailure(CURRENT_STAGE, "image_inspect_command_failed", status)
    try:
        rows = json.loads(raw)
        if type(rows) is not list or len(rows) != 1 or type(rows[0]) is not dict:
            raise ValueError
        identity = rows[0].get("Id")
        if type(identity) is not str or not re.fullmatch(r"(?:sha256:)?[a-f0-9]{64}", identity):
            raise ValueError
    except (ValueError, TypeError):
        raise FixtureFailure(CURRENT_STAGE, "image_inspect_identity_shape") from None
    canonical = "sha256:" + identity.removeprefix("sha256:")
    if canonical != expected:
        raise FixtureFailure(CURRENT_STAGE, "image_inspect_identity_mismatch")


def verify_image(image, env):
    stage("rootless_identity")
    checked(os.getuid()!=0 and re.fullmatch(r"sha256:[a-f0-9]{64}",image),"expected rootless preloaded image ID")
    stage("podman_info")
    status, out, _ = bounded([PODMAN,"info","--format","json"],env)
    checked(status==0,"podman preflight unavailable")
    stage("rootless_cgroup_v2")
    host=json.loads(out)["host"]
    checked(host["security"]["rootless"] is True and host["cgroupVersion"]=="v2","rootless cgroup-v2 required")
    stage("local_image_inspect")
    status,out,_=bounded([PODMAN,"image","inspect",image],env)
    check_inspected_image(status,out,image)
    # A multiarch pull may store a platform digest plus the requested
    # manifest alias. Resolve the fixed digest as a second local inspect;
    # no pull or network operation is allowed here.
    stage("fixed_digest_inspect")
    status,out,_=bounded([PODMAN,"image","inspect",PIN],env)
    check_inspected_image(status,out,image)


def run_isolated(image, source, env):
    name="renovo-bundler-leaf-"+uuid.uuid4().hex
    argv=[PODMAN,"run","--name="+name,"--rm","--pull=never","--network=none","--no-hosts",
          "--http-proxy=false","--image-volume=ignore","--read-only","--read-only-tmpfs=false",
          "--tmpfs=/tmp:rw,nosuid,nodev,noexec,size=32m,mode=1777",
          "--workdir=/tmp","--env=HOME=/tmp","--user=65534:65534","--cap-drop=all",
          "--security-opt=no-new-privileges","--ipc=private","--pid=private","--uts=private",
          "--cgroupns=private","--cgroups=enabled","--cpus=1","--log-driver=none","--sdnotify=ignore",
          "--pids-limit=64","--memory=512m","--memory-swap=512m","--timeout=90",
          "--entrypoint=/usr/bin/env",image,"-i","PATH=/usr/local/bin:/usr/bin:/bin","HOME=/tmp",
          "SOURCE_DATE_EPOCH=1796083200","ruby","-e",source]
    try:
        stage("isolated_runtime")
        status,stdout,_=bounded(argv,env,100)
        if status != 0:
            raise runtime_failure(stdout,status)
        stage("isolated_report_decode")
        return json.loads(stdout)
    finally:
        # Only the fixture's own random name, never unrelated containers.
        previous = CURRENT_STAGE
        stage("isolated_cleanup")
        status,_,_=bounded([PODMAN,"rm","--force","--ignore",name],env,10)
        checked(status==0,"isolated fixture cleanup failed")
        stage(previous)


def verify_report(report):
    names={"renovo-bundler-leaf","renovo-bundler-retained"}
    expected={("renovo-bundler-leaf","1.0.0"),("renovo-bundler-leaf","1.1.0"),("renovo-bundler-retained","2.0.0")}
    archives={}
    for row in report["archives"]:
        key=(row["name"],row["version"])
        checked(key not in archives and key in expected,"archive identity roster")
        raw=base64.b64decode(row["archive_base64"],validate=True)
        checked(0<len(raw)<=65536 and hashlib.sha256(raw).hexdigest()==row["sha256"],"archive digest")
        archives[key]=row["sha256"]
    checked(set(archives)==expected and len(set(archives.values()))==3,"complete archive roster")
    checked(report["network_requests"]==report["installations"]==report["package_builds"]==0,"unexpected effects")
    for mode in ("paired","maintenance"):
        pair=report[mode]
        checked(pair["repeat_same"] is True and pair["before"]!=pair["after"],"repeat/update bytes")
        checked((pair["old_manifest"]==pair["new_manifest"])==(mode=="maintenance"),"manifest mode")
        for text,version in ((pair["before"],"1.0.0"),(pair["after"],"1.1.0")):
            expected_lines=[f"  renovo-bundler-leaf ({version}) sha256={archives['renovo-bundler-leaf',version]}",
                            f"  renovo-bundler-retained (2.0.0) sha256={archives['renovo-bundler-retained','2.0.0']}"]
            checked(all(line in text.splitlines() for line in expected_lines),"missing exact lock archive checksum")
        checked(all(name in pair["before"] and name in pair["after"] for name in names),"missing lock package")
    return archives


def native_probe(binary,report,archives):
    env={"PATH":"/usr/bin:/bin"}
    def verify(command,data):
        payload=json.dumps(data,separators=(",",":")).encode()
        status,out,_=bounded([str(binary),command],env,15,payload)
        checked(status in (0,1) and bool(out)==(status==0),"unexpected native status")
        return status
    graph={}
    for mode in ("paired","maintenance"):
        pair=report[mode]
        graph[mode]=[verify("verify-bundler-graph",dict(schema=1,manifest=pair[m],lock=pair[l]))
                     for m,l in (("old_manifest","before"),("new_manifest","after"))]
    pair=report["paired"]
    checked(archives['renovo-bundler-leaf','1.1.0'] in pair["after"],"receipt not bound")
    graph["paired_legacy_flat"]=verify("verify-bundler",dict(file="Gemfile",
        original_manifest=pair["old_manifest"],original_lock=pair["before"],candidate_lock=pair["after"],
        trusted=[dict(package="renovo-bundler-leaf",version="1.1.0",
                      checksum=archives['renovo-bundler-leaf','1.1.0'])]))
    return graph


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--image",required=True,help="already locally loaded fixed Ruby image SHA256 ID")
    parser.add_argument("--binary",type=Path)
    parser.add_argument("--capture",type=Path)
    args=parser.parse_args()
    env=podman_env()
    verify_image(args.image,env)
    stage("fixture_source")
    source=Path(__file__).resolve().with_name("bundler_leaf_runtime.rb").read_text()
    checked(len(source)<32768,"fixture source too large")
    report=run_isolated(args.image,source,env)
    stage("host_receipt_validation")
    archives=verify_report(report)
    report["fixed_image_reference"]=PIN
    report["fixed_image_id"]=args.image
    report["isolation_preflight"]=True
    if args.binary:
        stage("native_comparison")
        binary=args.binary.resolve(strict=True)
        report["native"]=native_probe(binary,report,archives)
        with binary.open("rb") as file:
            report["native_sha256"]=hashlib.file_digest(file,"sha256").hexdigest()
    stage("capture_output")
    serialized=json.dumps(report,sort_keys=True,indent=2)+"\n"
    if args.capture:
        with args.capture.open("x",encoding="utf-8") as output:
            output.write(serialized)
    summary={key:value for key,value in report.items() if key not in ("paired","maintenance","archives")}
    summary["scope"]="inert_synthetic_metadata_only"
    summary["archive_receipts"]=[dict(name=name,version=version,sha256=digest)
                                 for (name,version),digest in sorted(archives.items())]
    print(json.dumps(summary,sort_keys=True))
    observations={}
    for mode in ("paired","maintenance"):
        source=report[mode]
        evidence={key:source[key] for key in ("stale_frozen_status","stale_frozen_preserved","repeat_same")}
        for key in ("old_manifest","new_manifest","before","after"):
            label={"before":"old_lock","after":"new_lock"}.get(key,key)
            evidence[label+"_sha256"]=hashlib.sha256(source[key].encode()).hexdigest()
        observations[mode]=evidence
    print(json.dumps(observations,sort_keys=True))


if __name__=="__main__":
    try:
        main()
    except FixtureFailure as failure:
        print(json.dumps(failure.report, sort_keys=True))
        raise SystemExit(1) from None
    except Exception:
        print(json.dumps(FixtureFailure(CURRENT_STAGE, "wrapper_check_failed").report, sort_keys=True))
        raise SystemExit(1) from None
