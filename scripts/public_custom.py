"""Check the pinned workflow manager offline, independently of repository policy."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from public_corpus import read_files

PROJECT = "pi-speed-mode"
WORKFLOW = ".github/workflows/ci.yml"
CONFIG = "renovate.json5"
ACCEPT = ("", " packageName=tool", " lookupName=tool versioning=semver")
DENY = (" registryUrl=https://example.invalid", " extractVersion=custom",
        " versioning=pep440", " packageName=different")


def pinned(root, inventory):
    hashes = inventory[PROJECT]["files"]
    return read_files(root / PROJECT, {key: hashes[key] for key in (WORKFLOW, CONFIG)})


def replay(binary, files):
    with tempfile.TemporaryDirectory() as work:
        def run(command, payload, *args, deny=False):
            proc = subprocess.run([binary, command, *args], cwd=work, env={}, timeout=30,
                                  input=payload.encode(), capture_output=True)
            if deny:
                if (proc.returncode != 1 or proc.stdout
                        or proc.stderr != b"renovo: custom extraction failed\n"):
                    raise ValueError("unexpected rejection")
                return
            if proc.returncode or proc.stderr:
                raise ValueError("command failed")
            return json.loads(proc.stdout)

        managers = run("migrate", files[CONFIG])["customManagers"]
        if len(managers) != 1 or managers[0]["customType"] != "regex":
            raise ValueError("expected a single regex manager")
        policy = {"customManagers": managers, "enabledManagers": ["custom.regex"]}

        def snapshot(source):
            return json.dumps({"files": {WORKFLOW: source}, "config": json.dumps(policy),
                               "releases": {"npm:tool": ["1.2.4"]}})

        workflow = files[WORKFLOW]
        if any(d["manager"] == "custom.regex" for d in run("extract", snapshot(workflow))):
            raise ValueError("unexpected baseline annotation")

        def annotation(options, version):
            return (f"\n  # renovate: datasource=npm depName=tool{options}\n"
                    f'  DEMO_VERSION: "{version}"\n')

        expected = dict(current="1.2.3", manager="custom.regex", file=WORKFLOW,
                        name="tool", datasource="npm")
        for options in ACCEPT:
            raw = snapshot(workflow + annotation(options, "1.2.3"))
            matches = [d for d in run("extract", raw) if d["manager"] == "custom.regex"]
            if matches != [expected]:
                raise ValueError("unexpected extraction")
            patch = run("patch", raw, "npm:tool")
            if patch != {WORKFLOW: workflow + annotation(options, "1.2.4")}:
                raise ValueError("non-local edit")
            plan = run("plan", snapshot(patch[WORKFLOW]))
            if plan["dependencies"] != 1 or plan["groups"] or plan["warnings"]:
                raise ValueError("invalid followup")
        for options in DENY:
            raw = snapshot(workflow + annotation("", "1.2.3") + annotation(options, "1.2.3"))
            run("extract", raw, deny=True)
    return dict(baseline=0, patched=len(ACCEPT), held=len(DENY))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        inventory = Path(__file__).resolve().parents[1] / "fixtures/public-corpus.json"
        files = pinned(args.root, json.loads(inventory.read_bytes()))
        print(json.dumps(replay(args.binary.resolve(strict=True), files), sort_keys=True))
    except (OSError, KeyError, IndexError, TypeError, ValueError, subprocess.SubprocessError):
        print("public custom manager replay failed")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
