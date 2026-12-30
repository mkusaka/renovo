#!/usr/bin/python3 -I
"""Check the private CLI in a disposable namespace using synthetic tools and grants."""
import argparse
import errno
from hashlib import sha256
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import time

ROOT = Path("/tmp")
MANIFEST = '{"dependencies":{"demo":"1.0.0"}}'
GEMFILE = "source 'https://rubygems.org'\ngem 'rake', '12.0.0'\n"
IMAGES = {"npm": "sha256:" + "a"*64, "bundler": "sha256:" + "b"*64}
LOCKS = {"package-lock.json": '{"lockfileVersion":3,"packages":{"":{"dependencies":{"demo":"1.1.0"}},"node_modules/demo":{"version":"1.1.0"}}}',
         "Gemfile.lock": "GEM\n  specs:\n    rake (13.2.1)\nPLATFORMS\n  ruby\nDEPENDENCIES\n  rake (= 13.2.1)\n"}


def require(ok):
    if not ok:
        raise ValueError("private rehearsal mismatch")


def expect_record(raw, expected):
    """Do not let duplicate fields or JSON numbers stand in for booleans."""
    def unique(fields):
        result = dict(fields)
        require(len(result) == len(fields))
        return result

    require(0 < len(raw) <= 4096)
    record = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    require(json.dumps(record, sort_keys=True) == json.dumps(expected, sort_keys=True))


def claim_identity(path):
    """Reject incomplete claims and detect replacement during a replay."""
    require(path.exists())
    info = path.lstat()
    require(stat.S_ISREG(info.st_mode) and stat.S_IMODE(info.st_mode) == 0o600)
    require(info.st_uid == os.getuid() and info.st_nlink == 1 and info.st_size == 0)
    return info.st_dev, info.st_ino, info.st_ctime_ns


def check_descriptors():
    # Inspect flags only. The directory descriptor used by listdir closes
    # before iteration, so a vanished entry is expected.
    for entry in os.listdir("/proc/self/fdinfo"):
        number = int(entry)
        if number > 2:
            try:
                require(not os.get_inheritable(number))
            except OSError as error:
                require(error.errno == errno.EBADF)


# These URLs describe an isolated curl contract. The rehearsal mounts
# only the local stand-in and never resolves either hostname.
REGISTRY_PAIR = {
    "npm": ("npm", "demo", "https://registry.npmjs.org/demo", "1.1.0"),
    "bundler": ("rubygems", "rake", "https://rubygems.org/api/v1/versions/rake.json", "13.2.1"),
}


def tool(command):
    if (ROOT / 'inspecting').exists():
        (ROOT / 'unexpected-tool').touch()
        raise ValueError('unexpected inspection tool')
    worker = ROOT / "worker-case"
    if worker.exists():
        with (ROOT / "worker-calls").open("ab") as calls:
            calls.write(b"i" if sys.argv[1:2] == ["info"] else b"r")
        require(command == "podman")
    registry = ROOT / "registry-case"
    if registry.exists():
        with (ROOT / "registry-calls").open("ab") as calls:
            calls.write(b"x")
    hub = ROOT / "hub-case"
    if hub.exists():
        # Record even malformed attempts. A denial after invoking curl
        # cannot count as a successful origin check.
        with (ROOT / "hub-calls").open("ab") as calls:
            calls.write(b"x")
    check_descriptors()
    args = sys.argv[1:]
    require(os.getcwd() == "/" and set(os.environ) <= {"LC_CTYPE", "PATH"})
    require("synthetic" not in repr(args))
    if registry.exists():
        require(command == "curl" and "PATH" not in os.environ)
        manager = registry.read_text()
        _, name, endpoint, version = REGISTRY_PAIR[manager]
        require(args[-2:] == ["--url", endpoint] and args.count("--url") == 1)
        require(args[args.index("--header") + 1] == "@-" and args.count("--header") == 1)
        require(sys.stdin.buffer.read(128) == f"Authorization: Bearer synthetic-{manager}\n".encode())
        page = ({"name": name, "versions": {version: {"name": name, "version": version}}}
                if manager == "npm"
                else [{"number": version, "platform": "ruby", "prerelease": False}])
        sys.stdout.buffer.write(encode(page) + b"200")
        with (ROOT / "registry-calls").open("ab") as calls:
            calls.write(b"+")
        return
    if hub.exists():
        require(command == "curl" and "PATH" not in os.environ)
        fixture = json.loads(hub.read_bytes())
        require(args[-3:] == ["--url", fixture["endpoint"], "--include"])
        require(args[args.index("--header") + 1] == "@-")
        require(sys.stdin.buffer.read(128) == b"Authorization: Bearer synthetic-local-only\n")
        body = encode(fixture["page"])
        header = f"HTTP/1.1 200 OK\r\nContent-Length: {len(body)}\r\n\r\n".encode()
        sys.stdout.buffer.write(header + body + b"200")
        with (ROOT / "hub-calls").open("ab") as calls:
            calls.write(b"+")
        return
    if command == "curl":
        require("PATH" not in os.environ and args[-2] == "--url")
        name = args[-1].split("/")[-1]
        require(name in IMAGES and args[-1] == "https://registry.invalid/" + name)
        require(sys.stdin.read() == f"Authorization: Bearer synthetic-{name}\n")
        (ROOT / ("lookup-" + name)).touch(exist_ok=False)
        data = {"name": "demo", "versions": {"1.1.0": {}}} if name == "npm" else [{"number": "13.2.1"}]
        print(json.dumps(data) + "200", end="")
    elif args == ["info", "--format", "json"]:
        print('{"host":{"security":{"rootless":true},"cgroupVersion":"v2"}}')
    else:
        require(args[0] == "run" and args[-2] == "-c")
        sample = json.loads(worker.read_bytes()) if worker.exists() else None
        if sample and "paired" in sample:
            return paired_reply(args, sample["paired"])
        require({"--network=none", "--pull=never", "--http-proxy=false", "--read-only",
                 "--user=65534:65534", "--cap-drop=all", "--memory=128m"} <= set(args))
        if not worker.exists():
            require(all((ROOT / ("lookup-" + key)).exists() for key in IMAGES))
        name, = [k for k, v in IMAGES.items() if args[-3] == v]
        manifest = MANIFEST.replace("1.0.0", "1.1.0") if name == "npm" else GEMFILE.replace("12.0.0", "13.2.1")
        data = manifest.encode("utf-8")
        prior = sample["prior"].encode() if sample else b""
        frame = f"{len(data)}:{len(prior)}\n".encode("ascii")
        require(sys.stdin.buffer.read() == frame + data + prior)
        require(("npm install --offline" if name == "npm" else "bundle lock --local") in args[-1])
        if sample:
            require(name == sample["manager"])
            print(sample["reply"], end="", flush=True)
            with (ROOT / "worker-calls").open("ab") as calls:
                calls.write(b"+")
            return
        (ROOT / ("run-" + name)).write_text(str(os.getpid()))
        print(LOCKS["package-lock.json" if name == "npm" else "Gemfile.lock"], end="")


def encode(value):
    return json.dumps(value, separators=(",", ":")).encode()


def python_route():
    return dict(manager="pep621", datasource="pypi", package="demo", workspace="tools",
                endpoint="https://registry.invalid/pypi/demo/json", handle="only-pep621")


def route_checks():
    """A valid check must be just as offline as a rejected one."""
    marker = ROOT / "inspecting"
    unexpected = ROOT / "unexpected-tool"
    scope = dict(repository="org/project", workspace="app", manager="npm",
                 datasource="npm", package="demo")
    grant = dict(scope=scope, mode="bearer", endpoint="https://registry.invalid/npm", ttl_seconds=30)
    route = dict(job=scope, grant=grant)
    sibling = python_route()
    endpoint = sibling.pop("endpoint")
    sibling.pop("handle")
    sibling["repository"] = "example/fixture"
    metadata = dict(scope=sibling, mode="bearer", endpoint=endpoint, ttl_seconds=30)
    marker.touch(exist_ok=False)
    try:
        require(not unexpected.exists())
        for request, valid in (
            (dict(route, grant=dict(grant, mode="public")), True),
            (route, True),
            (dict(route, job=dict(scope, workspace="other")), False),
            (dict(route, bearer=None), False),
            (dict(job=sibling, grant=metadata), True),
        ):
            result = subprocess.run(["/renovo", "lookup", "--check-route"], env={}, close_fds=True,
                                    input=encode(request), capture_output=True, timeout=15)
            require(not unexpected.exists())
            if valid:
                require(result.returncode == 0 and not result.stderr)
                expect_record(result.stdout, dict(routes_checked=1))
            else:
                require(result.returncode == 1 and not result.stdout)
                require(result.stderr == b"renovo: metadata route check failed\n")
    finally:
        marker.unlink()


# The two managers use distinct immutable images and differently sized
# reservations even when the aggregate budget requires sequential dispatch.
PAIR = {"npm": ("apps/site", "package-lock.json", 128, 8192),
        "bundler": ("services/api", "Gemfile.lock", 96, 4096)}


def paired_reply(args, mode):
    """Inspect the actual launcher contract without running a container."""
    name, = [key for key, image in IMAGES.items() if args[-3] == image]
    _, lock, memory, peak = PAIR[name]
    maximum = memory * 1024 * 1024
    # Compare the complete option multiset. A second --network or --memory
    # must not override a checked value. No bind or shared volume is valid.
    expected = ["--interactive", "--rm", "--pull=never", "--network=none",
                "--no-hosts", "--http-proxy=false", "--image-volume=ignore",
                "--read-only", "--read-only-tmpfs=false",
                "--tmpfs=/tmp:rw,nosuid,nodev,noexec,size=32m,mode=1777",
                "--workdir=/tmp", "--env=HOME=/tmp", "--user=65534:65534",
                "--cap-drop=all", "--security-opt=no-new-privileges",
                "--ipc=private", "--pid=private", "--uts=private", "--cgroupns=private",
                "--cgroups=enabled", "--cpus=1", "--log-driver=none", "--sdnotify=ignore",
                "--pids-limit=64", f"--memory={memory}m", f"--memory-swap={memory}m",
                "--timeout=30", "--entrypoint=/bin/sh"]
    require(sorted(args[2:-3]) == sorted(expected))
    launch = args[1].removeprefix("--name=renovo-")
    require(launch != args[1] and len(launch) == 24 and launch.isascii() and launch.isalnum())
    script = args[-1]
    steps = [f'bounded "$memory" {maximum}', 'bounded "$tasks" 64',
             "umask 077\nmkdir workspace\ncd workspace\n", "IFS= read -r frame",
             "npm install --offline" if name == "npm" else "bundle lock --local",
             "/sys/fs/cgroup/memory.events", "/sys/fs/cgroup/pids.events", "cat " + lock]
    cursor = 0
    for step in steps:
        cursor = script.index(step, cursor) + len(step)
    require(("bundle lock" if name == "npm" else "npm install") not in script)
    require(all(workspace not in script for workspace, *_ in PAIR.values()))
    require(("RENOVO-MEMORY/1" in script[cursor:]) == (mode != "files"))
    manifest = (MANIFEST.replace("1.0.0", "1.1.0") if name == "npm"
                else GEMFILE.replace("12.0.0", "13.2.1")).encode()
    prior = ("previous-" + name).encode()
    frame = f"{len(manifest)}:{len(prior)}\n".encode()
    require(sys.stdin.buffer.read() == frame + manifest + prior)
    reply = LOCKS[lock].encode()
    if mode != "files":
        if mode == "excess" and name == "npm":
            maximum += 1
        reply += f"\0RENOVO-MEMORY/1\n{maximum}\n{peak}\n".encode()
    with (ROOT / ("pair-" + name)).open("x") as marker:
        marker.write(launch)
    sys.stdout.buffer.write(reply)
    sys.stdout.buffer.flush()
    with (ROOT / "worker-calls").open("ab") as calls:
        calls.write(b"+")


def paired_workers(body):
    """Exercise two offline jobs before creating any policy or secret file."""
    fixture, calls = ROOT / "worker-case", ROOT / "worker-calls"
    markers = [ROOT / ("pair-" + name) for name in PAIR]
    batch = json.loads(body)
    expected = {}
    for update in batch["group"]["updates"]:
        dep = update["dep"]
        name = dep["manager"]
        workspace, lock, memory, _ = PAIR[name]
        batch["managers"][name]["memory_mib"] = memory
        source = batch["files"].pop(dep["file"])
        dep["file"] = workspace + "/" + dep["file"]
        batch["files"][dep["file"]] = source
        path = workspace + "/" + lock
        batch["files"][path] = "previous-" + name
        expected[path] = LOCKS[lock]
    # The launcher generates a fresh random cleanup name for each run.
    # A fixed per-manager name would look distinct inside any one batch.
    launches = set()
    for mode, capacity in [("files", 224), ("parallel", 224), ("serial", 128), ("excess", 128)]:
        try:
            fixture.write_bytes(encode(dict(paired=mode)))
            calls.write_bytes(b"")
            batch["capacity_mib"] = capacity
            command = "artifacts" if mode == "files" else "artifact-memory"
            result = subprocess.run(["/renovo", command], input=encode(batch), env={},
                                    capture_output=True, timeout=30)
            events = calls.read_bytes()
            require(sorted(events) == sorted(b"ir+ir+"))
            names = {marker.read_text() for marker in markers}
            require(len(names) == 2 and launches.isdisjoint(names))
            launches.update(names)
            if capacity == 128:
                require(events == b"ir+ir+")
            if mode == "excess":
                require(result.returncode == 1 and not result.stdout)
                require(result.stderr == b"renovo: artifact batch failed\n")
                continue
            require(result.returncode == 0 and not result.stderr)
            if mode == "files":
                expect_record(result.stdout, expected)
                continue
            stats = dict(queued_jobs=2, queued_mib=224, pending_jobs=0, pending_mib=0,
                         peak_reserved_mib=capacity, peak_outstanding_jobs=2 if capacity == 224 else 1,
                         budget_stalls=0 if capacity == 224 else 1, accepted_jobs=2, reserved_at_exit_mib=0)
            workers = [dict(maximum_bytes=96 * 1024 * 1024, peak_bytes=4096),
                       dict(maximum_bytes=128 * 1024 * 1024, peak_bytes=8192)]
            expect_record(result.stdout, dict(schema=1, stats=stats, workers=workers,
                                              largest_worker_peak_bytes=8192))
        finally:
            for path in [fixture, calls, *markers]:
                path.unlink(missing_ok=True)

    # Bundler sorts before npm and fits both budgets. No job should
    # reach even Podman info when the last admission would be invalid.
    idle = dict(queued_jobs=0, queued_mib=0, pending_jobs=0, pending_mib=0,
                peak_reserved_mib=0, peak_outstanding_jobs=0, budget_stalls=0,
                accepted_jobs=0, reserved_at_exit_mib=0)
    for mode, error in [("capacity", b"invalid artifact batch"), ("image", b"artifact batch failed")]:
        invalid = dict(batch, capacity_mib=127 if mode == "capacity" else 128)
        if mode == "image":
            invalid["managers"] = dict(batch["managers"], npm=dict(batch["managers"]["npm"],
                                                                   image="fixture:latest"))
        try:
            fixture.write_bytes(encode(dict(paired=mode)))
            calls.write_bytes(b"")
            result = subprocess.run(["/renovo", "artifact-stats"], input=encode(invalid), env={},
                                    capture_output=True, timeout=15)
            require(not calls.read_bytes() and not any(os.path.lexists(path) for path in markers))
            require(result.returncode == 1 and result.stderr == b"renovo: " + error + b"\n")
            expect_record(result.stdout, dict(schema=1, success=False, stats=idle))
        finally:
            for path in [fixture, calls, *markers]:
                path.unlink(missing_ok=True)


def worker_sources(body):
    """Replay resolver output before provisioning any approval or secret."""
    fixture = ROOT / "worker-case"
    calls = ROOT / "worker-calls"

    def verify(manager, lock, reply, *, accepted, prior=""):
        batch = json.loads(body)
        updates = [u for u in batch["group"]["updates"] if u["dep"]["manager"] == manager]
        update, = updates
        path = update["dep"]["file"]
        batch["group"]["updates"] = updates
        batch["managers"] = {manager: batch["managers"][manager]}
        batch["files"] = {path: batch["files"][path]}
        if prior:
            batch["files"][lock] = prior
        fixture.write_bytes(encode(dict(manager=manager, prior=prior, reply=reply)))
        calls.write_bytes(b"")
        result = subprocess.run(["/renovo", "artifacts"], input=encode(batch), env={},
                                capture_output=True, timeout=15)
        # Require one preflight and a complete worker response. Early
        # admission failures cannot establish output rejection.
        require(calls.read_bytes() == b"ir+")
        if accepted:
            require(result.returncode == 0 and not result.stderr)
            expect_record(result.stdout, {lock: reply})
        else:
            require(result.returncode == 1 and not result.stdout)
            require(result.stderr == b"renovo: artifact batch failed\n")

    try:
        for locator, accepted in (("https://mirror.invalid/npm/demo/-/demo-1.1.0.tgz", True),
                                  ("file:../demo.tgz", False)):
            # npm 11.21.3 offline kept the existing install locator after
            # editing only the manifest and root requirement.
            data = json.loads(LOCKS["package-lock.json"])
            data["packages"]["node_modules/demo"]["resolved"] = locator
            reply = encode(data).decode()
            data["packages"][""]["dependencies"]["demo"] = "1.0.0"
            verify("npm", "package-lock.json", reply, prior=encode(data).decode(), accepted=accepted)
        lock = LOCKS["Gemfile.lock"]
        verify("bundler", "Gemfile.lock", lock, accepted=True)
        for source in ("PATH", "GIT", "PLUGIN SOURCE"):
            verify("bundler", "Gemfile.lock", lock.replace("GEM", source, 1), accepted=False)
    finally:
        fixture.unlink(missing_ok=True)
        calls.unlink(missing_ok=True)


def registry_pairs():
    """Matching scopes must still reject another feed or a sibling package."""
    fixture = ROOT / "registry-case"
    calls = ROOT / "registry-calls"
    try:
        for manager, (source, package, endpoint, version) in REGISTRY_PAIR.items():
            fixture.write_text(manager)
            scope = dict(repository="org/project", workspace=PAIR[manager][0], manager=manager,
                         datasource=source, package=package)
            other, = [row[2] for key, row in REGISTRY_PAIR.items() if key != manager]
            for target in (endpoint, other, endpoint.replace(package, "sibling")):
                calls.write_bytes(b"")
                grant = dict(scope=scope, mode="bearer", endpoint=target, ttl_seconds=30)
                body = encode(dict(job=scope, grant=grant, bearer=f"synthetic-{manager}"))
                result = subprocess.run(["/renovo", "lookup-paired"], input=body, env={},
                                        capture_output=True, timeout=35, close_fds=True)
                if target == endpoint:
                    require(calls.read_bytes() == b"x+")
                    require(result.returncode == 0 and not result.stderr)
                    expect_record(result.stdout, [version])
                else:
                    # A failed HTTP exchange or response decode is too late.
                    require(calls.read_bytes() == b"")
                    require(result.returncode == 1 and not result.stdout)
                    require(result.stderr == b"renovo: paired metadata lookup failed\n")
    finally:
        fixture.unlink(missing_ok=True)
        calls.unlink(missing_ok=True)


def hub_aliases():
    """Only inside the private rehearsal, with the synthetic curl installed."""
    current = "https://hub.docker.com/v2/namespaces/team/repositories/base/tags"
    legacy = "https://hub.docker.com/v2/repositories/team/base/tags/"
    library = "https://hub.docker.com/v2/repositories/library/base/tags"
    complete = dict(count=1, next=None, previous=None, results=[dict(name="1.2.3")])
    fixture = ROOT / "hub-case"
    calls = ROOT / "hub-calls"

    def verify(endpoint, package, *, allowed=True, page=None):
        fixture.write_bytes(encode(dict(endpoint=endpoint, page=complete if page is None else page)))
        calls.write_bytes(b"")
        scope = dict(repository="org/project", workspace="app", manager="dockerfile",
                     datasource="docker", package=package)
        grant = dict(scope=scope, mode="bearer", endpoint=endpoint, ttl_seconds=30)
        body = encode(dict(job=scope, grant=grant, bearer="synthetic-local-only"))
        result = subprocess.run(["/renovo", "lookup-paired"], input=body, env={},
                                capture_output=True, timeout=35)
        require(calls.read_bytes() == (b"x+" if allowed else b""))
        if allowed and page is None:
            require(result.returncode == 0 and not result.stderr)
            expect_record(result.stdout, ["1.2.3"])
        else:
            require(result.returncode == 1 and not result.stdout)
            require(result.stderr == b"renovo: paired metadata lookup failed\n")

    try:
        for endpoint in (current, legacy):
            for package in ("docker.io/team/base", "team/base"):
                verify(endpoint, package)
        for package in ("base", "docker.io/base", "library/base", "docker.io/library/base"):
            verify(library, package)
        for package in ("other/base", "team/other", "registry.invalid/team/base"):
            verify(current, package, allowed=False)
        for host in ("hub.docker.com:5443", "hub.docker.com.invalid"):
            verify(current.replace("hub.docker.com", host), "team/base", allowed=False)
        for page in (dict(complete, next="more"), dict(complete, previous="earlier"),
                     dict(complete, count=2), dict(name="team/base", tags=["1.2.3"])):
            verify(current, "docker.io/team/base", page=page)
    finally:
        fixture.unlink(missing_ok=True)
        calls.unlink(missing_ok=True)


def inspect_scopes(control, policy, body, *, switch=False):
    """A stale binding consumes its approval. Repair alone must not permit a retry."""
    base = json.loads(policy)
    issued = base["issued_at"]

    def approval(index):
        path = Path(control["policy"]).with_name(f"inspect-{index}")
        data = encode(dict(base, schema=3, issued_at=issued-index, expires_at=issued+60-index))
        path.write_bytes(data)
        return dict(control, policy=str(path), policy_sha256=sha256(data).hexdigest())

    claims = {}

    def probe(request, *, accept=False, dispatch=False, binary="/renovo"):
        pin = request["policy_sha256"]
        marker = Path(request["state"]) / ("used-" + pin)
        if pin in claims:
            require(claim_identity(marker) == claims[pin])
        else:
            require(not os.path.lexists(marker))
        args = [] if dispatch else ["--check-scopes"]
        result = subprocess.run([binary, "private-artifacts", *args], env={}, capture_output=True,
                                input=encode(request)+b"\n"+body, timeout=15)
        identity = claim_identity(marker)
        require(claims.setdefault(pin, identity) == identity)
        if accept:
            require(result.returncode == 0 and not result.stderr)
            expect_record(result.stdout, dict(schema=1, offline=True, scopes_checked=2))
        else:
            require(result.returncode == 1 and not result.stdout)
            require(result.stderr == b"renovo: private artifact batch failed\n")
        require(not any(Path(request["output"]).iterdir()) and not any(Path(request["launches"]).iterdir()))
        require(not (ROOT / "unexpected-tool").exists())
        require(not any(ROOT.glob("lookup-*")) and not any(ROOT.glob("run-*")))

    indicator = ROOT / "inspecting"
    indicator.touch(exist_ok=False)
    binding = Path(control["secrets"]) / "only-bundler"
    original = binding.read_bytes()
    summary = dict(scopes_checked=2, stale_denials=1, replay_denials=1, dispatch_denials=1)
    try:
        stale = approval(0)
        binding.write_bytes((binding.parent / "only-npm").read_bytes())
        probe(stale)
        binding.write_bytes(original)
        probe(stale)
        probe(approval(1), accept=True)
        probe(approval(2), dispatch=True)
        if switch:
            # Each selected build must reject every earlier inspection pin,
            # including the first build's own pin when it is selected again.
            current = ROOT / "current"
            pending = ROOT / "pending"
            used = []
            for index, target in enumerate(("/previous", "/renovo", "/previous"), start=3):
                pending.symlink_to(target)
                pending.replace(current)
                # Select the control envelope for the running binary, even
                # on replay. An unreadable envelope cannot prove pin reuse.
                def selected(request):
                    envelope = dict(request)
                    if target == "/previous":
                        envelope.update(schema=1, scoped_credentials=True)
                    else:
                        envelope["schema"] = 2
                        envelope.pop("scoped_credentials", None)
                    return envelope

                for old in used:
                    probe(selected(old), binary=str(current))
                fresh = approval(index)
                probe(selected(fresh), accept=True, binary=str(current))
                used.append(fresh)
            summary["switch"] = dict(selections=3, replay_denials=3)
    finally:
        binding.write_bytes(original)
        indicator.unlink()
    return summary


def idle_denial(result, option, control):
    require(result.returncode == 1 and result.stderr == b"renovo: private artifact batch failed\n")
    if option == "--stats":
        stats = dict(queued_jobs=0, queued_mib=0, pending_jobs=0, pending_mib=0,
                     peak_reserved_mib=0, peak_outstanding_jobs=0, budget_stalls=0,
                     accepted_jobs=0, reserved_at_exit_mib=0)
        expect_record(result.stdout, dict(schema=1, success=False, stats=stats, artifacts=None))
    else:
        require(not result.stdout)
    require(not any(Path(control["output"]).iterdir()) and not any(Path(control["launches"]).iterdir()))
    require(not (ROOT / "unexpected-tool").exists())
    require(not any(ROOT.glob("lookup-*")) and not any(ROOT.glob("run-*")))


def reject_busy_ledger(control, body):
    """A competing process holds the ledger. Do not spend the next approval."""
    import fcntl
    marker = ROOT / "inspecting"
    used = Path(control["state"]) / ("used-" + control["policy_sha256"])
    require(not os.path.lexists(used))
    denied = 0
    ledger = os.open(control["launches"], os.O_RDONLY | os.O_DIRECTORY)
    try:
        fcntl.flock(ledger, fcntl.LOCK_EX | fcntl.LOCK_NB)
        marker.touch(exist_ok=False)
        try:
            for option in ([], ["--stats"]):
                result = subprocess.run(["/renovo", "private-artifacts", *option], env={}, capture_output=True,
                                        input=encode(control)+b"\n"+body, timeout=15, close_fds=True)
                idle_denial(result, option[0] if option else None, control)
                require(not os.path.lexists(used))
                denied += 1
        finally:
            marker.unlink()
    finally:
        os.close(ledger)
    return denied


def invalid_batches(policy, body):
    for path, value in (("package.json", MANIFEST.replace("1.0.0", "1.0.5")),
                        ("package-lock.json", "invalid\0prior")):
        batch = json.loads(body)
        batch["files"][path] = value
        yield batch, json.loads(policy)

    # The first manager (Bundler) fits, but the last job does not.
    batch = json.loads(body)
    batch["managers"]["npm"]["memory_mib"] = batch["capacity_mib"] + 1
    yield batch, json.loads(policy)

    # A metadata route is not a lockfile worker. Give the final sibling
    # its own valid binding and a fitting profile so neither is missing.
    batch = json.loads(body)
    batch["workers"] = 3
    batch["capacity_mib"] = 384
    batch["managers"]["pep621"] = dict(image="sha256:" + "c"*64, memory_mib=128, timeout_secs=30)
    dep = dict(manager="pep621", datasource="pypi", name="demo", current="1.0.0", file="tools/pyproject.toml")
    batch["group"]["updates"].append(dict(dep=dep, next="1.1.0"))
    batch["files"][dep["file"]] = '[project]\nname = "tools"\nversion = "1.0.0"\ndependencies = ["demo==1.0.0"]\n'
    approval = json.loads(policy)
    approval["routes"].append(python_route())
    yield batch, approval


def reject_invalid_edits(control, policy, body):
    """Pin invalid worker inputs exactly so a digest mismatch cannot explain denial."""
    denied = 0
    marker = ROOT / "inspecting"
    marker.touch(exist_ok=False)
    try:
        for batch, base in invalid_batches(policy, body):
            raw = encode(batch)
            sibling = None
            if "pep621" in batch["managers"]:
                route = base["routes"][-1]
                sibling = Path(control["secrets"]) / route["handle"]
                header = dict(route, schema=1, repository=control["repository"])
                with sibling.open("xb") as stream:
                    stream.write(encode(header) + b"\nsynthetic-pep621")
            try:
                for schema, option in ((2, "--stats"), (3, "--check-scopes")):
                    data = encode(dict(base, schema=schema, batch_sha256=sha256(raw).hexdigest()))
                    digest = sha256(data).hexdigest()
                    approval = Path(control["policy"]).with_name(f"invalid-edit-{denied}")
                    approval.write_bytes(data)
                    request = dict(control, policy=str(approval), policy_sha256=digest)
                    used = Path(control["state"]) / ("used-" + digest)
                    require(not os.path.lexists(used))
                    result = subprocess.run(["/renovo", "private-artifacts", option], env={}, capture_output=True,
                                            input=encode(request)+b"\n"+raw, timeout=15)
                    idle_denial(result, option, control)
                    # Source::load consumes the pin before complete worker validation.
                    claim_identity(used)
                    denied += 1
            finally:
                if sibling:
                    sibling.unlink()
    finally:
        marker.unlink()
    return denied


def workload():
    routes, updates, managers = [], [], {}
    for manager, datasource, package, current, target, path in (
        ("npm", "npm", "demo", "1.0.0", "1.1.0", "package.json"),
        ("bundler", "rubygems", "rake", "12.0.0", "13.2.1", "Gemfile"),
    ):
        handle = "only-" + manager
        routes.append(dict(manager=manager, datasource=datasource, package=package, workspace=".",
                           endpoint="https://registry.invalid/" + manager, handle=handle))
        dep = dict(manager=manager, datasource=datasource, name=package, current=current, file=path)
        updates.append(dict(dep=dep, next=target))
        managers[manager] = dict(image=IMAGES[manager], memory_mib=128, timeout_secs=30)
    body = encode(dict(schema=1, workers=2, capacity_mib=256, managers=managers,
                       group=dict(name="test", updates=updates),
                       files={"package.json": MANIFEST, "Gemfile": GEMFILE}))
    return routes, body


def exercise(*, switch=False):
    os.umask(0o077)
    revision = "d"*40
    repo = "example/fixture"
    for name in ("grants", "secrets", "state"):
        (ROOT / name).mkdir()
    routes, body = workload()
    now = int(time.time())
    policy = encode(dict(schema=2, batch_sha256=sha256(body).hexdigest(), issued_at=now, expires_at=now+60,
                         repository=repo, revision=revision, routes=routes))
    grant = ROOT / "grants" / "policy"
    grant.write_bytes(policy)
    inspection = None
    approved_claim = None
    offsets = {"mismatch": 1, "scope": 2, "raw": 3}
    for attempt in (*offsets, "approved", "replay"):
        for route in routes:
            header = dict(route, schema=1, repository=repo)
            if attempt == "scope":
                header["workspace"] = "unapproved"
            # Both unbound values are valid for the synthetic transport.
            # Falling back to legacy mode would reach a tool and fail this test.
            prefix = b"" if attempt == "raw" else encode(header) + b"\n"
            (ROOT / "secrets" / route["handle"]).write_bytes(
                prefix + b"synthetic-" + route["manager"].encode("ascii")
            )
        output = ROOT / ("output-" + attempt)
        launches = ROOT / ("launches-" + attempt)
        output.mkdir()
        launches.mkdir()
        control = dict(schema=2, repository=repo, revision=revision, policy_sha256=sha256(policy).hexdigest(),
                       policy=str(grant), secrets=str(ROOT / "secrets"), state=str(ROOT / "state"),
                       launches=str(launches), output=str(output))
        if attempt in offsets:
            offset = offsets[attempt]
            stale = grant.with_name(attempt)
            stale.write_bytes(encode(dict(json.loads(policy), issued_at=now-offset, expires_at=now+60-offset)))
            control.update(policy=str(stale), policy_sha256=sha256(stale.read_bytes()).hexdigest())
        if attempt == "approved":
            inspection = inspect_scopes(control, policy, body, switch=switch)
            inspection["invalid_input_denials"] = reject_invalid_edits(control, policy, body)
            inspection["busy_ledger_denials"] = reject_busy_ledger(control, body)
        data = body + (b" " if attempt == "mismatch" else b"")
        approved = attempt == "approved"
        used = ROOT / "state" / ("used-" + control["policy_sha256"])
        require(used.exists() == (attempt == "replay"))
        marker = ROOT / "inspecting"
        if not approved:
            marker.touch(exist_ok=False)
        try:
            proc = subprocess.run(["/renovo", "private-artifacts", "--stats"], env={}, capture_output=True,
                                  input=encode(control)+b"\n"+data, timeout=45)
        finally:
            if not approved:
                marker.unlink()
        require(not (ROOT / "unexpected-tool").exists())
        identity = claim_identity(used)
        if approved:
            approved_claim = identity
        if attempt == "replay":
            require(identity == approved_claim)
        require(proc.returncode == (0 if approved else 1))
        require(proc.stderr == (b"" if approved else b"renovo: private artifact batch failed\n"))
        count = 2 if approved else 0
        summary = dict(schema=1, files=2, bytes=sum(map(len, LOCKS.values()))) if approved else None
        expected = dict(queued_jobs=count, queued_mib=count*128, pending_jobs=0, pending_mib=0,
                        peak_reserved_mib=count*128, peak_outstanding_jobs=count, budget_stalls=0,
                        accepted_jobs=count, reserved_at_exit_mib=0)
        expect_record(proc.stdout, dict(schema=1, success=approved, stats=expected, artifacts=summary))
        if approved:
            result, = output.iterdir()
            info = result.lstat()
            require(result.name == "artifacts.json" and stat.S_ISREG(info.st_mode))
            require(stat.S_IMODE(info.st_mode) == 0o600 and info.st_uid == os.getuid())
            require(info.st_nlink == 1 and 0 < info.st_size <= 4096)
            expect_record(result.read_bytes(), LOCKS)
            require(len({(ROOT / ("run-"+key)).read_text() for key in IMAGES}) == 2)
            for item in [*ROOT.glob("run-*"), *ROOT.glob("lookup-*")]:
                item.unlink()
        else:
            require(not any(output.iterdir()) and not any(launches.iterdir()))
            require(not any(ROOT.glob("lookup-*")) and not any(ROOT.glob("run-*")))
    require(inspection is not None)
    print(json.dumps(dict(simulated=True, workers=2, denied=4, accepted=1, inspection=inspection)))


def checked_summary(raw, *, switch):
    """Only publish the known counters for the selected rehearsal."""
    inspection = dict(scopes_checked=2, stale_denials=1, replay_denials=1, dispatch_denials=1)
    if switch:
        inspection["switch"] = dict(selections=3, replay_denials=3)
    inspection["invalid_input_denials"] = 8
    inspection["busy_ledger_denials"] = 2
    expected = dict(simulated=True, workers=2, denied=4, accepted=1, inspection=inspection)
    expect_record(raw, expected)
    return expected


if __name__ == "__main__":
    stage = None
    try:
        if __file__ in ("/usr/bin/curl", "/usr/bin/podman"):
            tool(Path(__file__).name)
        elif __file__ == "/exercise.py":
            require(sys.argv[1:] in (["--child"], ["--child", "--switch"]))
            os.umask(0o077)
            stage = 71
            route_checks()
            stage = 72
            hub_aliases()
            stage = 76
            registry_pairs()
            stage = 73
            worker_sources(workload()[1])
            stage = 74
            paired_workers(workload()[1])
            stage = 75
            exercise(switch="--switch" in sys.argv)
        else:
            parser = argparse.ArgumentParser(description=__doc__)
            parser.add_argument("--binary", type=Path, required=True)
            parser.add_argument("--previous", type=Path,
                                help="exercise inspection pin reuse across upgrade and rollback")
            sys.path.insert(0, str(Path(__file__).resolve().parent))
            from rehearsal_namespace import run
            args = parser.parse_args()
            switch = args.previous is not None
            raw = run(args.binary, Path(__file__), ("curl", "podman"),
                      ["--switch"] if switch else [], previous=args.previous)
            print(json.dumps(checked_summary(raw, switch=switch)))
    except (OSError, ValueError, TypeError, KeyError, RecursionError, subprocess.SubprocessError):
        # Only the child communicates a fixed stage number. Never print an
        # exception containing a path, command line, tool output or grant.
        if stage is not None:
            raise SystemExit(stage) from None
        raise SystemExit("Private CLI rehearsal failed") from None
