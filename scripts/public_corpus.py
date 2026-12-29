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


def replay(binary, files):
    config = files.pop("renovate.json5", None)
    snapshot = {"files": files, "config": "{}", "releases": {}}
    with tempfile.TemporaryDirectory() as work:
        def run(*args, optional=False):
            proc = subprocess.run([binary, *args], cwd=work, env={}, timeout=90,
                                  input=json.dumps(snapshot).encode(), capture_output=True)
            if proc.returncode:
                if (optional and proc.returncode == 1 and not proc.stdout
                        and proc.stderr == b"renovo: invalid or unsupported config\n"):
                    return None
                raise ValueError("command failed")
            return json.loads(proc.stdout)

        deps = run("extract")
        snapshot["releases"] = probes(deps)
        if config is not None:
            snapshot["config"] = config
            accepted = run("plan", optional=True) is not None
        else:
            accepted = None
        snapshot["config"] = "{packageRules:[{matchManagers:['github-actions'],versioning:'loose'}]}"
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
            result = replay(binary, read_files(args.root / name, case["files"]))
            print(name, json.dumps(result, sort_keys=True))
            failures += result != case.get("expected")
        except (OSError, KeyError, ValueError, subprocess.SubprocessError):
            print("public snapshot replay failed")
            failures += 1
    return int(not corpus or failures != 0)


if __name__ == "__main__":
    raise SystemExit(main())
