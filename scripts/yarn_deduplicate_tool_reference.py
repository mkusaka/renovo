"""Independent fixed yarn-deduplicate CLI replay over inert Yarn Classic locks.

No package installation, package scripts or external registry at execution.
The CLI and its four dependency archives must be supplied from the fixed
official npm release artifacts; verify exact hashes and extract a complete
member allowlist into a private temporary directory. Run the tool in a
network-isolated user namespace with Node filesystem permissions.
"""
import argparse
import base64
import hashlib
import io
import json
import os
from pathlib import Path
import re
import subprocess
import tarfile
import tempfile

from compare import load, require
from groups_oracle import verify
import yarn_dedupe_oracle as oracle

PIN = Path(__file__).resolve().with_name("yarn_deduplicate_tool_pin.json")
PACKAGES = {
    "yarn-deduplicate": ("6.0.2", "280966ca5d7d80d6a298a5a0fbe0e79b09e3bfb51d1091a8241385bf2f857584"),
    "@yarnpkg/lockfile": ("1.1.0", "1fc6fdaf70323755351ae9e10c719891a20c03e6d12d4fc940877aece1993944"),
    "commander": ("10.0.1", "ea1f4642cf8b38ab798a87915022d00f81bc1d108811a4b635b3926f5a1ff7d2"),
    "semver": ("7.8.6", "c6584c324e8b1e5d0403c6c16ee2b25dd61567c13f0449a58820350c21cd71bf"),
    "tslib": ("2.8.1", "66f635d5eeabae44807534976913a102cf615b9a045368359c9f79ae6ee2119e"),
}
DEPENDENCIES = {"@yarnpkg/lockfile": "^1.1.0", "commander": "^10.0.1",
                "semver": "^7.5.0", "tslib": "^2.5.0"}
MAX_ARCHIVE = 2 * 1024 * 1024
MAX_MEMBER = 4 * 1024 * 1024
MAX_EXPANDED = 8 * 1024 * 1024
MAX_MEMBERS = 512
MAX_LOCK = 1024 * 1024

COMPARE = """
import { readFileSync } from 'node:fs';
import { parseSyml } from '@yarnpkg/parsers';
const canonical = value => {
  if (Array.isArray(value)) return value.map(canonical);
  if (value && typeof value === 'object')
    return Object.fromEntries(Object.keys(value).sort().map(k => [k, canonical(value[k])]));
  return value;
};
function parse(lock) {
  const result = {};
  const parsed = parseSyml(lock);
  if (Object.hasOwn(parsed, '__metadata')) throw Error('not classic');
  for (const [key, record] of Object.entries(parsed)) {
    for (const selector of key.split(', ')) {
      if (Object.hasOwn(result, selector)) throw Error('duplicate selector');
      result[selector] = canonical(record);
    }
  }
  return canonical(result);
}
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const cases = JSON.parse(readFileSync(0, 'utf8'));
console.log(JSON.stringify({rows:cases.map(fixture => {
  const before = parse(fixture.before);
  if (fixture.actual === null)
    return {name: fixture.name, accepted: false, matches: false, changed_selectors: null,
            repeat_semantic_noop: null, byte_matches: null};
  const actual = parse(fixture.actual);
  const names = new Set([...Object.keys(before), ...Object.keys(actual)]);
  return {name: fixture.name, accepted: true,
    matches: fixture.expected === null ? null : same(actual, parse(fixture.expected)),
    changed_selectors: [...names].filter(name => !same(before[name], actual[name])).length,
    repeat_semantic_noop: fixture.repeat === null ? null : same(actual, parse(fixture.repeat)),
    byte_matches: fixture.expected === null ? null : fixture.actual === fixture.expected};
})}));
"""


def sha(data):
    return hashlib.sha256(data).hexdigest()


def member_parts(raw):
    parts = raw.split("/")
    require(len(raw) <= 256 and len(parts) <= 16 and parts[0] == "package")
    require(all(re.fullmatch(r"[A-Za-z0-9._@+-]+", part) and part not in (".", "..")
                for part in parts))
    return parts


def pins():
    manifest = load(PIN.read_bytes())
    require(manifest["schema"] == 1)
    packages = manifest["packages"]
    require(len(packages) == len(PACKAGES))
    require({p["name"]: (p["version"], p["sha256"]) for p in packages} == PACKAGES)
    require(sum(len(p["members"]) for p in packages) == 99)
    for package in packages:
        name = package["name"]
        require(re.fullmatch(r"[A-Za-z0-9_.-]+\.tgz", package["filename"]))
        require(0 < package["size"] <= MAX_ARCHIVE and len(package["members"]) <= MAX_MEMBERS)
        require(package["dependencies"] == (DEPENDENCIES if name == "yarn-deduplicate" else {}))
        for member, detail in package["members"].items():
            parts = member_parts(member)
            if detail["kind"] == "directory":
                require(parts == ["package"] and detail["size"] == 0)
            else:
                require(detail["kind"] == "file" and len(parts) > 1
                        and 0 <= detail["size"] <= MAX_MEMBER
                        and re.fullmatch(r"[0-9a-f]{64}", detail["sha256"]))
    return packages


def extract_verified(package, archives, modules):
    source = archives / package["filename"]
    require(source.is_file() and not source.is_symlink())
    with source.open("rb") as handle:
        blob = handle.read(MAX_ARCHIVE + 1)
    require(len(blob) == package["size"] and sha(blob) == package["sha256"])
    require("sha512-" + base64.b64encode(hashlib.sha512(blob).digest()).decode() == package["integrity"])
    require(hashlib.sha1(blob, usedforsecurity=False).hexdigest() == package["sha1"])
    root = modules / package["name"]
    root.mkdir(parents=True, exist_ok=False)
    table = package["members"]
    seen, folded, total = set(), {}, 0
    with tarfile.open(fileobj=io.BytesIO(blob), mode="r|gz") as tar:
        for entry in tar:
            parts = member_parts(entry.name)
            require(entry.name in table and entry.name not in seen)
            seen.add(entry.name)
            for count in range(1,len(parts)+1):
                prefix = "/".join(parts[:count])
                require(folded.setdefault(prefix.casefold(),prefix) == prefix)
            expected = table[entry.name]
            require(entry.size == expected["size"])
            if entry.isdir():
                require(expected["kind"] == "directory" and parts == ["package"] and entry.size == 0)
                continue
            require(entry.isreg() and not entry.sparse and expected["kind"] == "file"
                    and len(parts) > 1 and 0 <= entry.size <= MAX_MEMBER)
            total += entry.size
            require(total <= MAX_EXPANDED and len(seen) <= MAX_MEMBERS)
            handle = tar.extractfile(entry)
            require(handle is not None)
            payload = handle.read(entry.size + 1)
            require(len(payload) == entry.size and sha(payload) == expected["sha256"])
            destination = root.joinpath(*parts[1:])
            destination.parent.mkdir(parents=True, exist_ok=True)
            with destination.open("xb") as output:
                output.write(payload)
    require(seen == set(table))
    metadata = load((root / "package.json").read_bytes())
    require(metadata["name"] == package["name"] and metadata["version"] == package["version"])
    require(metadata.get("dependencies", {}) == package["dependencies"]
            and not metadata.get("optionalDependencies") and not metadata.get("peerDependencies"))
    if package["name"] == "yarn-deduplicate":
        require(metadata["bin"] == "./dist/cli.js")
    return root


def run_tool(node, cli, tool_root, work, lock):
    require(len(lock.encode()) <= MAX_LOCK)
    work.mkdir()
    path = work / "yarn.lock"
    path.write_bytes(lock.encode())
    env = {"PATH": os.environ["PATH"], "HOME": str(work)}
    command = ["unshare", "-Urn", "--", str(node), "--permission",
               f"--allow-fs-read={tool_root}", f"--allow-fs-read={work}",
               f"--allow-fs-write={work}", str(cli), "--strategy", "highest"]

    def execute():
        return subprocess.run(command, cwd=work, env=env, input=b"", capture_output=True, timeout=20)

    def read():
        require(path.is_file() and not path.is_symlink())
        with path.open("rb") as source:
            data = source.read(MAX_LOCK + 1)
        require(len(data) <= MAX_LOCK)
        return data.decode()

    first = execute()
    if first.returncode != 0:
        return None, None, first.returncode
    actual = read()
    again = execute()
    require(again.returncode == 0)
    return actual, read(), first.returncode


def compare(node, root, cases):
    verify(root)
    result = subprocess.run(
        [str(node), "--permission", "--allow-fs-read=.", "--input-type=module", "-e", COMPARE],
        cwd=root, input=json.dumps(cases).encode(), capture_output=True, check=True, timeout=90,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"})
    require(not result.stderr)
    rows = load(result.stdout)["rows"]
    require(isinstance(rows, list))
    return rows


def replay(root, archives, node, *, binary=None):
    packages = pins()
    cases = list(oracle.fixtures())
    require(load(oracle.CAPTURE.read_bytes()) == {"cases":cases})
    native = oracle.native(binary,cases) if binary is not None else None
    with tempfile.TemporaryDirectory(prefix="renovo-yarn-deduplicate-reference-") as scratch:
        private = Path(scratch)
        tool_root = private / "tool"
        modules = tool_root / "node_modules"
        for package in packages:
            extract_verified(package, archives, modules)
        cli = modules / "yarn-deduplicate/dist/cli.js"
        results = []
        for index, case in enumerate(cases):
            actual, repeat, code = run_tool(node, cli, tool_root, private / f"fixture-{index}", case["input"]["lock"])
            results.append(dict(name=case["name"], before=case["input"]["lock"],
                                expected=case["expected"]["lock"] if case["expected"] else None,
                                actual=actual, repeat=repeat, exit=code))
        comparisons = compare(node, root, results)
        for fixture, row in zip(results, comparisons, strict=True):
            require(row["name"] == fixture["name"])
            row["exit"] = fixture["exit"]
            row["repeat_byte_noop"] = (fixture["repeat"] == fixture["actual"]
                                       if fixture["actual"] is not None else None)
        # Failed actual runs for admitted cases are still mismatches.
        admitted_names = {fixture["name"] for fixture in results if fixture["expected"] is not None}
        admitted = [row for row in comparisons if row["name"] in admitted_names]
        held = [row for row in comparisons if row["name"] not in admitted_names]
        report = dict(tool="yarn-deduplicate@6.0.2", pins=len(packages), members=99,
                      network_namespace=True, package_installs=0, package_scripts=0,
                      admitted=len(admitted), admitted_semantic_matches=sum(row["matches"] is True for row in admitted),
                      admitted_byte_matches=sum(row["byte_matches"] is True for row in admitted),
                      admitted_repeat_semantic_noop=sum(row["repeat_semantic_noop"] is True for row in admitted),
                      admitted_repeat_byte_noop=sum(row["repeat_byte_noop"] is True for row in admitted),
                      native_held_tool_accepts=sum(row["accepted"] is True for row in held),
                      cases=comparisons)
        if native is not None:
            report["native"] = native
        return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="prepared pinned Renovate parser source")
    parser.add_argument("--archives", type=Path, required=True, help="five fixed official npm archive files")
    parser.add_argument("--node", type=Path, required=True, help="fixed trusted Node executable")
    parser.add_argument("--binary", type=Path, help="also check the exact native read-only preview against the same fixture")
    args = parser.parse_args()
    try:
        report = replay(args.root.resolve(strict=True), args.archives.resolve(strict=True),
                        args.node.resolve(strict=True),
                        binary=args.binary.resolve(strict=True) if args.binary else None)
        print(json.dumps(report, sort_keys=True))
        # Differences are emitted as evidence and fail the admitted gate.
        require(report["admitted"] == report["admitted_semantic_matches"]
                == report["admitted_byte_matches"] == report["admitted_repeat_semantic_noop"]
                == report["admitted_repeat_byte_noop"])
    except (OSError, ValueError, KeyError, TypeError, tarfile.TarError, subprocess.SubprocessError):
        parser.exit(1, "fixed standalone Yarn deduplicate comparison failed\n")


if __name__ == "__main__":
    main()
