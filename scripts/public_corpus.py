"""Offline replay of selected public manifests. Never install or execute a project."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile


def read_files(root, inventory):
    files = {}
    for name, digest in inventory.items():
        path = (root / name).resolve(strict=True)
        if not path.is_relative_to(root.resolve()) or path.stat().st_size > 4_000_000:
            raise ValueError("unexpected file")
        raw = path.read_bytes()
        if hashlib.sha256(raw).hexdigest() != digest:
            raise ValueError("snapshot mismatch")
        files[name] = raw.decode()
    return files


def probes(deps):
    releases = {}
    for dep in deps:
        current = dep["current"]
        key = dep["datasource"] + ":" + dep["name"]
        if key == "npm:pnpm" and dep["manager"] == "github-actions" and current.isdecimal():
            releases.setdefault(key, []).extend([current + ".0.0", f"{int(current)+1}.0.0"])
            continue
        releases.setdefault(key, []).append(re.sub(r"^(?:~> *|[~^])", "", current))
        short = re.fullmatch(r"v([0-9]+)", current)
        if short and dep["manager"] == "github-actions":
            releases[key].append(f"v{int(short[1])+1}")
        ruby = re.fullmatch(r"~> *([0-9]+)(?:\.[0-9]+)?", current)
        if ruby and dep["manager"] == "bundler":
            releases[key].append(f"{int(ruby[1])+1}.0.0")
        match = re.fullmatch(r"(?:[~^v]|~> *)?([0-9]+)\.([0-9]+)\.([0-9]+)", dep["current"])
        if match:
            major, minor, patch = map(int, match.groups())
            prefix = "v" if dep["current"].startswith("v") else ""
            releases[key].append(f"{prefix}{major}.{minor}.{patch+1}")
    return releases


GO_ARTIFACT_HOLD = b"renovo: Go module artifact verification required\n"
REVIEWED_ARTIFACT_HOLD = b"renovo: Cargo or Bundler lock requires paired verification\n"
PROVIDER_HOLD = b"renovo: provider comparison failed\n"


def toolchain(dep):
    return (dep["file"], dep["manager"], dep["datasource"], dep["name"]) == (
        "go.mod", "gomod", "golang-version", "go")


def go_group_rows(group):
    if group["checked_files"] != ["go.mod"]:
        raise ValueError("unexpected Go group paths")
    rows = []
    for job in group["jobs"]:
        if job["manager"] != "gomod" or job["workspace"] != "." or not job["updates"]:
            raise ValueError("unexpected Go job")
        for row in job["updates"]:
            dep = row["dep"]
            if (dep["file"] != "go.mod" or dep["manager"] != "gomod"
                    or (dep["datasource"] != "go" and not toolchain(dep))):
                raise ValueError("unexpected Go update")
            rows.append(row)
    if not rows:
        raise ValueError("empty Go group")
    return rows


def reviewed_manifest(files):
    if set(files) == {"Cargo.toml", "Cargo.lock"}:
        return ("Cargo.toml", "cargo", "crate")
    if set(files) == {"Gemfile", "Gemfile.lock"}:
        return ("Gemfile", "bundler", "rubygems")
    raise ValueError("unexpected reviewed companion fixture")


def reviewed_group_rows(group, files):
    manifest, manager, datasource = reviewed_manifest(files)
    if group["checked_files"] != [manifest]:
        raise ValueError("unexpected reviewed group paths")
    rows = []
    for job in group["jobs"]:
        if job["manager"] != manager or job["workspace"] != "." or not job["updates"]:
            raise ValueError("unexpected reviewed job")
        for row in job["updates"]:
            dep = row["dep"]
            if (dep["file"], dep["manager"], dep["datasource"]) != (manifest, manager, datasource):
                raise ValueError("unexpected reviewed update")
            rows.append(row)
    if not rows:
        raise ValueError("empty reviewed group")
    return rows


def pinned_plan(raw, digest):
    if (not isinstance(digest, str) or not re.fullmatch(r"[0-9a-f]{64}", digest)
            or hashlib.sha256(raw).hexdigest() != digest):
        raise ValueError("plan identity mismatch")
    return json.loads(raw)


def expect_refusal(process, stderr):
    if (process.returncode, process.stdout, process.stderr) != (1, b"", stderr):
        raise ValueError("unexpected guard outcome")


def checked_toolchain_patch(patch, original, rows):
    if len(rows) != 1 or not toolchain(rows[0]["dep"]):
        raise ValueError("unexpected toolchain group")
    current, target = rows[0]["dep"]["current"], rows[0]["next"]
    if not (re.fullmatch(r"[0-9]+(?:\.[0-9]+){1,2}", current)
            and re.fullmatch(r"[0-9]+(?:\.[0-9]+){1,2}", target)):
        raise ValueError("unexpected toolchain literal")
    expected, count = re.subn(r"(?m)^(go |toolchain go)" + re.escape(current) + r"$",
                              lambda match: match[1] + target, original)
    if count != 1 or expected == original or patch != {"go.mod": expected}:
        raise ValueError("toolchain patch changed unrelated bytes")


def replay(binary, files, *, go_plan_sha256=None, reviewed_plan_sha256=None):
    config = files.pop("renovate.json5", None)
    snapshot = {"files": files, "config": "{}", "releases": {}}
    with tempfile.TemporaryDirectory() as work:
        def invoke(*args):
            return subprocess.run([binary, *args], cwd=work, env={}, timeout=90,
                                  input=json.dumps(snapshot).encode(), capture_output=True)

        def run(*args, optional=False, raw=False):
            proc = invoke(*args)
            if proc.returncode:
                if (optional and proc.returncode == 1 and not proc.stdout
                        and proc.stderr == b"renovo: invalid or unsupported config\n"):
                    return None
                raise ValueError("command failed")
            if raw:
                if proc.stderr:
                    raise ValueError("unexpected plan diagnostics")
                return proc.stdout
            return json.loads(proc.stdout)

        deps = run("extract")
        snapshot["releases"] = probes(deps)
        if config is not None:
            snapshot["config"] = config
            accepted = run("plan", optional=True) is not None
        else:
            accepted = None
        snapshot["config"] = "{packageRules:[{matchManagers:['github-actions'],versioning:'loose'}]}"
        if go_plan_sha256 is not None:
            if set(files) != {"go.mod", "go.sum"} or config is not None or reviewed_plan_sha256 is not None:
                raise ValueError("invalid pinned Go companion fixture")
            plan = pinned_plan(run("plan", raw=True), go_plan_sha256)
            return replay_go_artifact(binary, invoke, run, files, deps, snapshot, plan)
        if reviewed_plan_sha256 is not None:
            if config is not None:
                raise ValueError("unexpected reviewed config")
            reviewed_manifest(files)
            plan = pinned_plan(run("plan", raw=True), reviewed_plan_sha256)
            return replay_reviewed_artifact(binary, invoke, run, files, deps, plan)
        plan = run("plan")
        if not plan["warnings"]:
            audit = run("check-provider", str(binary))
            if audit["dependencies"] != len(deps) or audit["groups"] != len(plan["groups"]):
                raise ValueError("provider mismatch")
        patched = 0
        for group in plan["groups"]:
            patch = run("patch", group["name"])
            if not patch or any(k not in files or files[k] == v for k, v in patch.items()):
                raise ValueError("invalid patch")
            patched += 1
        return dict(extracted=len(deps), config_accepted=accepted, groups=len(plan["groups"]),
                    patched=patched, warnings=len(plan["warnings"]))


def replay_go_artifact(binary, invoke, run, files, deps, snapshot, plan):
    # Compare every originally planned group. A manifest edit that leaves
    # the reviewed root's go.sum unverified must fail closed, whereas a
    # toolchain-only edit may still proceed. The pinned full plan bytes
    # were captured independently before the artifact guard was added.
    if plan["warnings"] or not plan["groups"]:
        raise ValueError("incomplete Go plan")
    groups = [(group, go_group_rows(group)) for group in plan["groups"]]
    editable = [group for group, rows in groups if all(toolchain(row["dep"]) for row in rows)]
    held = len(groups) - len(editable)
    if not held:
        raise ValueError("expected a Go module artifact hold")
    expect_refusal(invoke("check-provider", str(binary)), PROVIDER_HOLD)
    patched = 0
    for group, rows in groups:
        if any(not toolchain(row["dep"]) for row in rows):
            expect_refusal(invoke("patch", group["name"]), GO_ARTIFACT_HOLD)
        else:
            checked_toolchain_patch(run("patch", group["name"]), files["go.mod"], rows)
            patched += 1
    # Independently compare all original manifest extraction and the
    # still-authorized toolchain edits through the ordinary provider
    # protocol. Keep go.sum present and every key in the release catalog;
    # replace only non-toolchain candidates with their exact current values.
    currents = {}
    for dep in deps:
        if not toolchain(dep):
            if (dep["file"], dep["manager"], dep["datasource"]) != ("go.mod", "gomod", "go"):
                raise ValueError("unexpected Go dependency")
            key = dep["datasource"] + ":" + dep["name"]
            versions = currents.setdefault(key, [])
            if dep["current"] not in versions:
                versions.append(dep["current"])
    for key, versions in currents.items():
        if key not in snapshot["releases"]:
            raise ValueError("missing catalog")
        snapshot["releases"][key] = versions
    safe_plan = run("plan")
    if safe_plan["warnings"] or safe_plan["groups"] != editable:
        raise ValueError("Go toolchain comparison drift")
    audit = run("check-provider", str(binary))
    if audit != {"schema": 1, "manifests": 2, "dependencies": len(deps), "groups": len(editable),
                 "edits": patched, "custom_dependencies": 0}:
        raise ValueError("Go provider mismatch")
    return dict(extracted=len(deps), config_accepted=None, groups=len(groups), patched=patched,
                held=held, warnings=0)


def replay_reviewed_artifact(binary, invoke, run, files, deps, plan):
    if plan["warnings"] or not plan["groups"]:
        raise ValueError("incomplete reviewed plan")
    identity = reviewed_manifest(files)
    if any((dep["file"], dep["manager"], dep["datasource"]) != identity for dep in deps):
        raise ValueError("unexpected reviewed dependency")
    groups = [(group, reviewed_group_rows(group, files)) for group in plan["groups"]]
    # This manifest-only peer comparison remains a useful read-only
    # positive test, but cannot grant authority to publish a stale lock.
    audit = run("check-provider", str(binary))
    if audit != {"schema": 1, "manifests": 2, "dependencies": len(deps), "groups": len(groups),
                 "edits": sum(len(rows) for _, rows in groups), "custom_dependencies": 0}:
        raise ValueError("reviewed provider mismatch")
    for group, _ in groups:
        expect_refusal(invoke("patch", group["name"]), REVIEWED_ARTIFACT_HOLD)
    return dict(extracted=len(deps), config_accepted=None, groups=len(groups), patched=0,
                held=len(groups), warnings=0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--inventory", type=Path, default=Path("fixtures/public-corpus.json"))
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    corpus = json.loads(args.inventory.read_bytes())
    failures = 0
    for name, case in corpus.items():
        try:
            if not re.fullmatch("[a-z0-9-]+", name):
                raise ValueError("invalid project")
            result = replay(binary, read_files(args.root / name, case["files"]),
                            go_plan_sha256=case.get("go_plan_sha256"),
                            reviewed_plan_sha256=case.get("reviewed_plan_sha256"))
            print(name, json.dumps(result, sort_keys=True))
            failures += result != case.get("expected")
        except (OSError, KeyError, ValueError, subprocess.SubprocessError):
            print("public snapshot replay failed")
            failures += 1
    return int(not corpus or failures != 0)


if __name__ == "__main__":
    raise SystemExit(main())
