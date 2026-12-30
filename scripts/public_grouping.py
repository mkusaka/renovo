"""Overlay four pinned manifests offline and check complete cross-manager groups."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from public_corpus import probes, read_files

# Project, manifest, expected extracted pins and synthetic updates.
CASES = {
    "npm": ("pi-speed-mode", "package.json", 6, 6),
    "cargo": ("lunox", "Cargo.toml", 2, 2),
    "gomod": ("gtok", "go.mod", 6, 6),
    "bundler": ("sentry-ruby-issue-repro", "Gemfile", 9, 5),
}


def require(condition):
    if not condition:
        raise ValueError("unexpected grouping result")


def pinned(root):
    path = Path(__file__).resolve().parents[1] / "fixtures/public-corpus.json"
    inventory = json.loads(path.read_bytes())
    files = {}
    for project, manifest, _, _ in CASES.values():
        digest = inventory[project]["files"][manifest]
        require(manifest not in files)
        files.update(read_files(root / project, {manifest: digest}))
    return files


def replay(binary, files):
    policy = {"packageRules": [{"matchManagers": list(CASES), "groupName": "review"}]}
    snapshot = {"files": files, "config": json.dumps(policy), "releases": {}}
    with tempfile.TemporaryDirectory() as work:
        def run(*args, incomplete=False):
            result = subprocess.run([binary, *args], env={}, cwd=work, timeout=30,
                                    input=json.dumps(snapshot).encode(), capture_output=True)
            if incomplete:
                require(result.returncode == 1 and not result.stdout
                        and result.stderr == b"renovo: incomplete lookup\n")
                return
            require(not result.returncode and not result.stderr)
            return json.loads(result.stdout)

        deps = run("extract")
        require(len(deps) == 23)
        for manager, (_, path, count, _) in CASES.items():
            require(sum(d["manager"] == manager and d["file"] == path for d in deps) == count)
        snapshot["releases"] = probes(deps)
        split = run("plan")
        require(not split["warnings"] and len(split["groups"]) == 2)
        jobs = {g["name"]: g["jobs"] for g in split["groups"]}
        require({j["manager"] for j in jobs["review"]} == set(CASES) - {"bundler"})
        require([j["manager"] for j in jobs["review (major)"]] == ["bundler"])

        # Exercise both inclusive and exclusion-only minimatch lists on
        # the same real declarations, preserving job and update identities.
        for selectors in [["@(npm|cargo)", "@(gomod|bundler)"], ["!@(dockerfile|nuget)"]]:
            policy["packageRules"][0]["matchManagers"] = selectors
            snapshot["config"] = json.dumps(policy)
            require(run("plan") == split)
        # Only npm needs section metadata. Leave unrelated managers on the
        # original policy, including the independently split major group.
        section = "{{#if (equals depType 'devDependencies')}}dev{{else}}other{{/if}}"
        snapshot["config"] = json.dumps({"packageRules": [
            {"matchManagers": list(CASES), "groupName": "review"},
            {"matchManagers": ["npm"], "groupName": section},
        ]})
        partition = run("plan")
        require(not partition["warnings"])
        by_name = {g["name"]: g["jobs"] for g in partition["groups"]}
        require(set(by_name) == {"dev", "other", "review", "review (major)"})
        require(by_name["review (major)"] == jobs["review (major)"])
        require(by_name["review"] == [j for j in jobs["review"] if j["manager"] != "npm"])
        manifest = json.loads(files["package.json"])
        sections = {"dev": sorted(manifest["devDependencies"]),
                    "other": [manifest["packageManager"].split("@")[0]]}
        for key, expected_names in sections.items():
            batch = by_name[key]
            require(len(batch) == 1 and batch[0]["manager"] == "npm")
            require(sorted(u["dep"]["name"] for u in batch[0]["updates"]) == expected_names)

        policy["packageRules"][0]["matchManagers"] = list(CASES)
        policy["separateMajorMinor"] = False
        snapshot["config"] = json.dumps(policy)
        plan = run("plan")
        require(not plan["warnings"] and len(plan["groups"]) == 1)
        group = plan["groups"][0]
        require(group["name"] == "review" and sorted(group["checked_files"]) == sorted(files))
        require(sorted(j["manager"] for j in group["jobs"]) == sorted(CASES))
        updates = [u for job in group["jobs"] for u in job["updates"]]
        split_updates = [u for batch in jobs.values() for j in batch for u in j["updates"]]
        require(sorted(json.dumps(u, sort_keys=True) for u in updates) ==
                sorted(json.dumps(u, sort_keys=True) for u in split_updates))
        expected = [d.copy() for d in deps]
        for job in group["jobs"]:
            manager = job["manager"]
            _, path, _, count = CASES[manager]
            require(len(job["updates"]) == count)
            for update in job["updates"]:
                dep = update["dep"]
                require(dep["file"] == path and dep["manager"] == manager)
                require(update["next"] != dep["current"])
                expected[expected.index(dep)]["current"] = update["next"]

            # A missing page must not yield the other managers' edits.
            dep = job["updates"][0]["dep"]
            key = dep["datasource"] + ":" + dep["name"]
            page = snapshot["releases"].pop(key)
            held = run("plan")
            require(held["warnings"] and not held["groups"])
            run("patch", "review", incomplete=True)
            snapshot["releases"][key] = page

        patch = run("patch", "review")
        require(set(patch) == set(files) and all(patch[k] != files[k] for k in files))
        snapshot["files"] = patch
        require(run("extract") == expected)
        again = run("plan")
        require(not again["warnings"] and not again["groups"])
        return dict(extracted=len(deps), updates=len(updates), default_groups=len(jobs),
                    joined_groups=len(plan["groups"]), jobs=len(group["jobs"]),
                    patched=len(patch), incomplete_held=len(CASES))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.binary.resolve(strict=True), pinned(args.root)), sort_keys=True))
    except (OSError, KeyError, IndexError, TypeError, ValueError, subprocess.SubprocessError):
        print("public grouping replay failed")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

