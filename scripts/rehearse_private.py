#!/usr/bin/python3 -I
"""Check the private CLI in a disposable namespace using synthetic tools and grants."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import subprocess
import sys
import time

ROOT = Path("/tmp")
MANIFEST = '{"dependencies":{"demo":"1.0.0"}}'
GEMFILE = "source 'https://rubygems.org'\ngem 'rake', '12.0.0'\n"
IMAGES = {"npm": "sha256:" + "a"*64, "bundler": "sha256:" + "b"*64}
LOCKS = {"package-lock.json": '{"lockfileVersion":3,"packages":{"":{"dependencies":{"demo":"1.1.0"}}}}',
         "Gemfile.lock": "GEM\n  specs:\n    rake (13.2.1)\nPLATFORMS\n  ruby\nDEPENDENCIES\n  rake (= 13.2.1)\n"}


def require(ok):
    if not ok:
        raise ValueError("private rehearsal mismatch")


def tool(command):
    args = sys.argv[1:]
    require(os.getcwd() == "/" and set(os.environ) <= {"LC_CTYPE", "PATH"})
    require("synthetic" not in repr(args))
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
        require({"--network=none", "--pull=never", "--http-proxy=false", "--read-only",
                 "--user=65534:65534", "--cap-drop=all", "--memory=128m"} <= set(args))
        require(all((ROOT / ("lookup-" + key)).exists() for key in IMAGES))
        name, = [k for k, v in IMAGES.items() if args[-3] == v]
        manifest = MANIFEST.replace("1.0.0", "1.1.0") if name == "npm" else GEMFILE.replace("12.0.0", "13.2.1")
        data = manifest.encode("utf-8")
        require(sys.stdin.buffer.read() == f"{len(data)}:0\n".encode("ascii") + data)
        require(("npm install --offline" if name == "npm" else "bundle lock --local") in args[-1])
        (ROOT / ("run-" + name)).write_text(str(os.getpid()))
        print(LOCKS["package-lock.json" if name == "npm" else "Gemfile.lock"], end="")


def encode(value):
    return json.dumps(value, separators=(",", ":")).encode()


def exercise():
    os.umask(0o077)
    revision = "d"*40
    repo = "example/fixture"
    for name in ("grants", "secrets", "state"):
        (ROOT / name).mkdir()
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
    now = int(time.time())
    policy = encode(dict(schema=2, batch_sha256=sha256(body).hexdigest(), issued_at=now, expires_at=now+60,
                         repository=repo, revision=revision, routes=routes))
    grant = ROOT / "grants" / "policy"
    grant.write_bytes(policy)
    for attempt in ("mismatch", "scope", "approved", "replay"):
        for route in routes:
            header = dict(route, schema=1, repository=repo)
            if attempt == "scope":
                header["workspace"] = "unapproved"
            (ROOT / "secrets" / route["handle"]).write_bytes(
                encode(header) + b"\nsynthetic-" + route["manager"].encode("ascii")
            )
        output = ROOT / ("output-" + attempt)
        launches = ROOT / ("launches-" + attempt)
        output.mkdir()
        launches.mkdir()
        control = dict(schema=1, scoped_credentials=True, repository=repo, revision=revision, policy_sha256=sha256(policy).hexdigest(),
                       policy=str(grant), secrets="/tmp/secrets", state="/tmp/state",
                       launches=str(launches), output=str(output))
        if attempt in ("mismatch", "scope"):
            offset = 1 if attempt == "mismatch" else 2
            stale = grant.with_name(attempt)
            stale.write_bytes(encode(dict(json.loads(policy), issued_at=now-offset, expires_at=now+60-offset)))
            control.update(policy=str(stale), policy_sha256=sha256(stale.read_bytes()).hexdigest())
        if attempt == "approved":
            for index, args in enumerate((["--check-scopes"], [])):
                inspection = grant.with_name(f"inspect-{index}")
                inspection.write_bytes(encode(dict(json.loads(policy), schema=3, issued_at=now-index,
                                                   expires_at=now+60-index)))
                probe = dict(control, policy=str(inspection), policy_sha256=sha256(inspection.read_bytes()).hexdigest())
                result = subprocess.run(["/renovo", "private-artifacts", *args], env={}, capture_output=True,
                                        input=encode(probe)+b"\n"+body, timeout=15)
                if index == 0:
                    require(result.returncode == 0 and not result.stderr)
                    require(json.loads(result.stdout) == dict(schema=1, offline=True, scopes_checked=2))
                else:
                    require(result.returncode == 1 and not result.stdout)
                    require(result.stderr == b"renovo: private artifact batch failed\n")
                require(not any(output.iterdir()) and not any(launches.iterdir()))
                require(not any(ROOT.glob("lookup-*")) and not any(ROOT.glob("run-*")))
        data = body + (b" " if attempt == "mismatch" else b"")
        proc = subprocess.run(["/renovo", "private-artifacts", "--stats"], env={}, capture_output=True,
                              input=encode(control)+b"\n"+data, timeout=45)
        approved = attempt == "approved"
        require(proc.returncode == (0 if approved else 1))
        require(proc.stderr == (b"" if approved else b"renovo: private artifact batch failed\n"))
        count = 2 if approved else 0
        summary = dict(schema=1, files=2, bytes=sum(map(len, LOCKS.values()))) if approved else None
        expected = dict(queued_jobs=count, queued_mib=count*128, pending_jobs=0, pending_mib=0,
                        peak_reserved_mib=count*128, peak_outstanding_jobs=count, budget_stalls=0,
                        accepted_jobs=count, reserved_at_exit_mib=0)
        require(json.loads(proc.stdout) == dict(schema=1, success=approved, stats=expected, artifacts=summary))
        if approved:
            result, = output.iterdir()
            require(result.name == "artifacts.json" and result.stat().st_mode & 0o077 == 0)
            require(json.loads(result.read_bytes()) == LOCKS)
            require(len({(ROOT / ("run-"+key)).read_text() for key in IMAGES}) == 2)
            for item in [*ROOT.glob("run-*"), *ROOT.glob("lookup-*")]:
                item.unlink()
        else:
            require(not any(output.iterdir()) and not any(launches.iterdir()))
            require(not any(ROOT.glob("lookup-*")) and not any(ROOT.glob("run-*")))
    print(json.dumps(dict(simulated=True, workers=2, denied=3, accepted=1)))


if __name__ == "__main__":
    try:
        if __file__ in ("/usr/bin/curl", "/usr/bin/podman"):
            tool(Path(__file__).name)
        elif __file__ == "/exercise.py" and sys.argv[1:] == ["--child"]:
            exercise()
        else:
            parser = argparse.ArgumentParser(description=__doc__)
            parser.add_argument("--binary", type=Path, required=True)
            sys.path.insert(0, str(Path(__file__).resolve().parent))
            from rehearsal_namespace import run
            run(parser.parse_args().binary, Path(__file__), ("curl", "podman"), [])
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError):
        raise SystemExit("Private CLI rehearsal failed") from None
