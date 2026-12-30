"""Compare a local Yarn v1 or pnpm v9 dev pin preview to the pinned upstream npm manager."""
import argparse
import base64
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from compare import REVISION, load, require
from groups_oracle import verify
from public_corpus import read_files
from public_yarn_graph import PROJECT
from review_pin_digest import commitment

PROBE = r"""
import {readFileSync} from 'node:fs';
import {mock} from 'node:test';
import json5 from 'json5';
import {GlobalConfig} from './lib/config/global.ts';
import {getConfig} from './lib/config/defaults.ts';
import {getManagerConfig, mergeChildConfig} from './lib/config/index.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {extractPackageJson} from './lib/modules/manager/npm/extract/common/package-file.ts';
import {getPnpmLock} from './lib/modules/manager/npm/extract/pnpm.ts';
import {parseAllDocuments} from 'yaml';
import {getYarnLock} from './lib/modules/manager/npm/extract/yarn.ts';
import {updateDependency} from './lib/modules/manager/npm/update/dependency/index.ts';
import {normalizeDepNames} from './lib/workers/repository/extract/manager-files.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
import {resolveRangeStrategy} from './lib/workers/repository/process/lookup/range-strategy.ts';
import {resolveCurrentVersion} from './lib/workers/repository/process/lookup/current.ts';
import npm from './lib/modules/versioning/npm/index.ts';
GlobalConfig.set({localDir:process.env.HOME});
const {raw, manifest, pnpm, scoped, conflict} = JSON.parse(readFileSync(0,'utf8'));
const {config} = await resolveConfigPresets(json5.parse(raw));
const policy = getManagerConfig(mergeChildConfig(getConfig(),config),'npm');
const {config:direct} = await resolveConfigPresets({extends:[':pinDevDependencies']});
const standalone = getManagerConfig(mergeChildConfig(getConfig(),direct),'npm');
const withOverride = async policy => {
  const {config} = await resolveConfigPresets(policy);
  return getManagerConfig(mergeChildConfig(getConfig(),config),'npm');
};
const runtimeOnly = await withOverride(scoped);
const exception = await withOverride(conflict);
let exceptions = 0;
async function read(file) {
  if (!pnpm) {
    const graph = await getYarnLock(file);
    if (!graph.isYarn1) throw Error('Expected Yarn Classic');
    return graph.lockedVersions;
  }
  const graph = await getPnpmLock(file);
  if (graph.lockfileVersion !== 9) throw Error('Expected pnpm v9');
  return graph.lockedVersionsWithPath['.'].devDependencies;
}
const old = await read('original.lock');
const next = await read('preview.lock');
const expected = {...old}, subsetExpected = {...old};
function documents(file) {
  return parseAllDocuments(readFileSync(process.env.HOME+'/'+file,'utf8')).map(doc=>{
    if (doc.errors.length) throw Error('Invalid YAML');
    return doc.toJS();
  });
}
const before = pnpm && documents('original.lock');
const subsetBefore = pnpm && documents('original.lock');
let subsetContent = manifest;
const packageFile = 'package.json';
let fileContent = manifest;
let pins = 0;
for (const dep of extractPackageJson(JSON.parse(manifest),packageFile).deps) {
  if (dep.depType !== 'devDependencies') continue;
  normalizeDepNames(dep);
  const selected = await applyPackageRules({...policy,...dep,packageFile});
  const strategy = resolveRangeStrategy(selected);
  const alsoPinned = await applyPackageRules({...standalone,...dep,packageFile});
  if (resolveRangeStrategy(alsoPinned) !== 'pin') throw Error('Unexpected standalone policy');
  if (strategy !== 'pin' || dep.skipReason) throw Error('Unexpected dev policy');
  const scopedRule = await applyPackageRules({...runtimeOnly,...dep,packageFile});
  if (resolveRangeStrategy(scopedRule) !== 'pin') throw Error('Unexpected scoped policy');
  const exceptionRule = await applyPackageRules({...exception,...dep,packageFile});
  if (resolveRangeStrategy(exceptionRule) === 'bump') exceptions++;
  else if (resolveRangeStrategy(exceptionRule) !== 'pin') throw Error('Unexpected exception');
  const descriptor = pnpm ? dep.packageName : dep.packageName+'@'+dep.currentValue;
  const locked = old[descriptor];
  if (!locked || !npm.matches(locked,dep.currentValue)) throw Error('Unresolved selector');
  const resolved = resolveCurrentVersion(dep.currentValue,locked,npm,strategy,locked,[{version:locked}]);
  const pin = npm.getPinnedValue?.(resolved) ?? resolved;
  if (pin !== locked) throw Error('Unexpected pin');
  if (npm.isSingleVersion(dep.currentValue)) continue;
  if (pnpm) {
    const entry = before.at(-1).importers['.'].devDependencies[descriptor];
    if (entry.specifier !== dep.currentValue) throw Error('Wrong specifier');
    entry.specifier = pin;
  } else {
    delete expected[descriptor];
    expected[dep.packageName+'@'+pin] = locked;
  }
  if (resolveRangeStrategy(exceptionRule) === 'pin') {
    if (pnpm) {
      subsetBefore.at(-1).importers['.'].devDependencies[descriptor].specifier = pin;
    } else {
      delete subsetExpected[descriptor];
      subsetExpected[dep.packageName+'@'+pin] = locked;
    }
    subsetContent = updateDependency({fileContent:subsetContent,packageFile,upgrade:{
      ...dep,updateType:'pin',isPin:true,newValue:pin,newVersion:pin
    }});
    if (!subsetContent) throw Error('Unapplied subset pin');
  }
  fileContent = updateDependency({fileContent,packageFile,upgrade:{
     ...dep,updateType:'pin',isPin:true,newValue:pin,newVersion:pin
  }});
  if (!fileContent) throw Error('Unapplied pin');
  pins++;
}
if (exceptions !== 1) throw Error('Expected one conflict');
const entries = x => JSON.stringify(Object.entries(x).sort());
if (entries(subsetExpected) !== entries(await read('subset.lock'))) throw Error('Subset graph mismatch');
if (pnpm && JSON.stringify(subsetBefore) !== JSON.stringify(documents('subset.lock'))) {
  throw Error('Unexpected subset importer edits');
}
if (entries(expected) !== entries(next)) throw Error('Graph mismatch');
if (pnpm && JSON.stringify(before) !== JSON.stringify(documents('preview.lock'))) {
  throw Error('Unexpected pnpm edits');
}
if (!pnpm) {
  for (const mode of ['shared','reuse','both']) {
    const prev = await read(mode+'.before');
    const after = await read(mode+'.after');
    const expected = {...prev,'dev@1.2.3':'1.2.3'};
    if (mode === 'reuse') delete expected['dev@^1.0.0'];
    if (prev['dev@^1.0.0'] !== '1.2.3' || entries(expected) !== entries(after)) {
      throw Error('Synthetic Yarn sharing mismatch');
    }
  }
}
const ages=[];
{
  const importer=pnpm?(await getPnpmLock('original.lock')).lockedVersionsWithPath['.']:null;
  mock.timers.enable({apis:['Date'],now:1700000000000});
  for (const dep of extractPackageJson(JSON.parse(manifest),packageFile).deps) {
    if (!['dependencies','devDependencies'].includes(dep.depType)) continue;
    normalizeDepNames(dep);
    const name=dep.packageName;
    if (npm.isSingleVersion(dep.currentValue)) continue;
    const locked=pnpm?importer[dep.depType][name]:old[name+'@'+dep.currentValue];
    if (!locked || !npm.matches(locked,dep.currentValue)) throw Error('Unresolved direct range');
    const age=86400-ages.length%2;
    const currentVersionTimestamp=new Date(Date.now()-age*1000).toISOString();
    const selected=await applyPackageRules({...dep,packageFile,manager:'npm',groupName:'recent',
      currentVersionTimestamp,packageRules:[{matchCurrentAge:'>= 1 day',groupName:'older'}]});
    ages.push([name,dep.currentValue,locked,age,selected.groupName]);
  }
}
console.log(JSON.stringify({pins,fileContent,subsetContent,ages,selectors:Object.keys(expected).length}));
"""


def shared_cases(preview, scratch):
    """Synthetic production siblings reference a development selector, its pin or both."""
    digest = base64.b64encode(bytes(64)).decode()

    def record(name, selectors, edge=None):
        header = ", ".join(f"{name}@{spec}" for spec in selectors)
        locator = f"https://registry.yarnpkg.com/{name}/-/{name}-1.2.3.tgz#{'ab' * 20}"
        deps = f'  dependencies:\n    dev "{edge}"\n' if edge else ""
        return (f'{header}:\n  version "1.2.3"\n  resolved "{locator}"\n'
                f'  integrity sha512-{digest}\n{deps}')

    for mode in ("shared", "reuse", "both"):
        prod = {"prod": "^1.0.0"}
        runtime = record("prod", ["^1.0.0"], "1.2.3" if mode == "reuse" else "^1.0.0")
        if mode == "both":
            prod["other"] = "^1.0.0"
            runtime += "\n" + record("other", ["^1.0.0"], "1.2.3")
        prefix = "# Synthetic\n# yarn lockfile v1\n\n" + runtime + "\n"
        manifest = json.dumps(dict(dependencies=prod, devDependencies={"dev": "^1.0.0"}))
        lock = prefix + record("dev", ["^1.0.0"] if mode == "shared" else ["1.2.3", "^1.0.0"])
        result = preview(manifest, lock)
        require(result["pins"] == 1 and result["lock"].startswith(prefix))
        require(load(result["manifest"]) == dict(dependencies=prod, devDependencies={"dev": "1.2.3"}))
        require(preview(result["manifest"], result["lock"]) == dict(result, pins=0))
        (Path(scratch) / (mode + ".before")).write_bytes(lock.encode())
        (Path(scratch) / (mode + ".after")).write_bytes(result["lock"].encode())


def committed_check(binary, command, envelope, expected, *, pnpm, selected):
    """Stage only the policy and two inputs in a private, remote-free Git repo."""
    with tempfile.TemporaryDirectory() as home:
        repo = Path(home) / "snapshot"
        repo.mkdir()
        env = dict(PATH="/usr/bin:/bin", HOME=home, GIT_CONFIG_NOSYSTEM="1",
                   GIT_CONFIG_GLOBAL="/dev/null", GIT_TERMINAL_PROMPT="0")

        def git(*args):
            return subprocess.run(["git", *args], cwd=repo, env=env, input=b"",
                                  check=True, timeout=20, capture_output=True).stdout

        algorithm = "sha256" if selected else "sha1"
        git("init", "-q", "--template=", "--object-format=" + algorithm, "-b", "main")
        lock = "pnpm-lock.yaml" if pnpm else "yarn.lock"
        if command == "verify-npm-dev-pins":
            lock = "package-lock.json"
        files = {"renovate.json5": envelope["config"], "package.json": envelope["manifest"],
                 lock: envelope["lock"]}
        for name, content in files.items():
            (repo / name).write_bytes(content.encode())
        git("add", "--", ".")
        git("-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
            "commit", "-qm", "Development pin inputs")
        base = git("rev-parse", "HEAD").decode().strip()
        args = [binary.resolve(strict=True), command, "--head", base]
        if selected:
            args.append("--selected")
        index = (repo / ".git/index").read_bytes()
        refs = git("show-ref")
        request = {key: envelope[key] for key in ("schema", "candidate_manifest", "candidate_lock")}
        proc = subprocess.run(args, input=json.dumps(request).encode(), env=env, cwd=repo,
                              check=True, timeout=30, capture_output=True)
        require(not proc.stderr and proc.stdout == expected)
        require(git("show-ref") == refs and (repo / ".git/index").read_bytes() == index)
        require(all((repo / name).read_bytes() == data.encode() for name, data in files.items()))

        if command != "verify-yarn-dev-pins":
            return

        # Simulate review in this remote-free fixture only. Never use the
        # candidate itself to authorize publication to a real repository.
        manifest_path, lock_path = Path(home) / "manifest", Path(home) / "lock"
        manifest_path.write_bytes(request["candidate_manifest"].encode())
        lock_path.write_bytes(request["candidate_lock"].encode())
        digest = commitment("yarn", "selected" if selected else "all", base,
                            repo / "renovate.json5", repo / "package.json", repo / lock,
                            manifest_path, lock_path)

        def branch(review):
            argv = [binary.resolve(strict=True), "branch-yarn-dev-pins", base, review]
            if selected:
                argv.append("--selected")
            return subprocess.run(argv, input=json.dumps(request).encode(), env=env, cwd=repo,
                                  timeout=30, capture_output=True)

        wrong = branch(("0" if digest[0] != "0" else "1") + digest[1:])
        require(wrong.returncode == 1 and not wrong.stdout and git("show-ref") == refs)
        for first in (True, False):
            proc = branch(digest)
            require(proc.returncode == 0 and not proc.stderr)
            result = load(proc.stdout)
            if first:
                created = result
            require(result["created"] is first and result == dict(created, created=first))
        commit = created["commit"]
        require(git("rev-parse", "refs/heads/" + created["branch"]).decode().strip() == commit)
        require(git("rev-parse", commit + "^").decode().strip() == base)
        require(git("show", commit + ":package.json") == manifest_path.read_bytes())
        require(git("show", commit + ":" + lock) == lock_path.read_bytes())
        require(git("show", commit + ":renovate.json5") == files["renovate.json5"].encode())
        require(git("rev-parse", "HEAD").decode().strip() == base and not git("remote"))
        require((repo / ".git/index").read_bytes() == index)
        require(all((repo / name).read_bytes() == data.encode() for name, data in files.items()))


def override_policies(manifest):
    # Synthetic override probes use the actual declaration names and versions.
    scoped = {"extends": ["config:best-practices"], "npm": {"rangeStrategy": "replace"},
              "packageRules": [{"matchDepTypes": ["dependencies"], "rangeStrategy": "bump"}]}
    dev_name = sorted(name for name, requirement in load(manifest)["devDependencies"].items()
                      if requirement.startswith(("^", "~")))[0]
    conflict = dict(scoped, packageRules=[{"matchDepTypes": ["devDependencies"],
                                           "matchDepNames": [dev_name], "rangeStrategy": "bump"}])
    return scoped, conflict


def verify_range_ages(binary, manifest, lock, rows, *, pnpm, mixed):
    # Real selectors and resolutions, synthetic timestamps and next versions.
    # The executable only plans. It never edits or publishes these files.
    require(len(rows) == (12 if mixed else 3 if pnpm else 14))
    count = 6 if pnpm and not mixed else len(rows)
    now = 1_700_000_000
    releases, published, expected = {}, {}, {}
    for name, current, locked, age, group in rows:
        require(current.startswith(("^", "~")) and name not in expected)
        require(group == ("older" if age == 86400 else "recent"))
        major, minor, _ = map(int, locked.split("."))
        target = f"{major}.{minor + 1}.0"
        key = "npm:" + name
        releases[key] = [locked, target]
        published[key] = {locked: now - age, target: now}
        expected[name] = (current, current[0] + target, group)
    policy = dict(rangeStrategy="bump", groupName="recent", packageRules=[
        dict(matchPackageNames=["*"], enabled=False),
        dict(matchPackageNames=sorted(expected), enabled=True),
        dict(matchPackageNames=sorted(expected), matchCurrentAge=">= 1 day", groupName="older"),
    ])
    lock_name = "pnpm-lock.yaml" if pnpm else "yarn.lock"
    payload = dict(files={"package.json": manifest, lock_name: lock},
                   config=json.dumps(policy), releases=releases,
                   time=dict(now=now, published=published))
    proc = subprocess.run([binary, "plan"], env={}, input=json.dumps(payload).encode(),
                          capture_output=True, check=True, timeout=30)
    report = load(proc.stdout)
    require(not proc.stderr and not report["warnings"] and report["dependencies"] == count)
    require(len(report["groups"]) == 2)
    rows_by_group = list(expected.values())
    for group in report["groups"]:
        job, = group["jobs"]
        require(job["manager"] == "npm" and len(job["updates"]) ==
                sum(1 for _, _, label in rows_by_group if label == group["name"]))
        for update in job["updates"]:
            dep = update["dep"]
            require(expected.pop(dep["name"]) == (dep["current"], update["next"], group["name"]))
    require(not expected)


def pnpm_peer_mutations(lock, identity):
    """Leave the direct importer and its own snapshot unchanged."""
    header = "\n  " + identity + ":"
    require(lock.count(header) == 2 and "(" + identity + ")" in lock)
    before, between, after = lock.split(header)
    replacement = "\n  replacement@0.0.0:"
    require(replacement not in lock and "sha512-" in between.split("\n\n", 1)[0])
    yield before + replacement + between + header + after
    yield before + header + between + replacement + after
    yield before + header + between.replace("sha512-", "sha256-", 1) + header + after


def pnpm_edge_mutations(lock, mixed):
    """Corrupt a transitive destination without modifying any importer or record key."""
    prefix, separator, snapshots = lock.rpartition("\nsnapshots:\n")
    require(separator)
    if not mixed:
        # Only the pi-speed-mode fixture has a separate pnpm tool document.
        # Keep its importer and the entire project document intact.
        tool, boundary, project = lock.rpartition("\n---\n")
        key = "  pnpm@12.26.0:\n"
        platform = "      '@pnpm/exe.linux-x64': 12.26.0\n"
        require(boundary and tool.count(key) == 2 and tool.count(platform) == 1)
        first, middle, last = tool.split(key)
        wrong = "  pnpm@12.26.1:\n"
        yield first + wrong + middle + key + last + boundary + project
        yield first + key + middle + wrong + last + boundary + project
        yield tool.replace(platform, platform.replace("12.26.0", "12.26.1")) + boundary + project
    edge = ("      strip-ansi-cjs: strip-ansi@6.0.1\n" if mixed
            else "      json-schema-to-ts: 3.1.1\n")
    require(edge in snapshots and "999.999.999" not in snapshots)
    stale = edge.replace("6.0.1" if mixed else "3.1.1", "999.999.999")
    for replacement in (stale, edge + edge):
        yield prefix + separator + snapshots.replace(edge, replacement, 1)
    # yaml also occurs in required peer suffixes in the mixed project.
    # The dependency path itself remains optional.
    leaf = "yaml@2.7.0" if mixed else "'@oxfmt/binding-android-arm-eabi@0.81.0'"
    flagged = f"  {leaf}:\n    optional: true\n"
    require(snapshots.count(flagged) == 1)
    yield prefix + separator + snapshots.replace(flagged, f"  {leaf}: {{}}\n")
    # An internally complete self-cycle has no incoming importer path.
    name = "unused-fixture@1.0.0"
    require(name not in lock)
    package = "  " + name + ":\n    resolution: {integrity: sha512-" + "A" * 86 + "==}\n"
    snapshot = "  " + name + ":\n    dependencies:\n      unused-fixture: 1.0.0\n"
    yield prefix + "\n" + package + separator + snapshots + "\n" + snapshot


def compare(root, binary, corpus, *, pnpm=False, mixed=False):
    verify(root)
    inventory = load((Path(__file__).resolve().parents[1] / "fixtures/public-corpus.json").read_bytes())
    project = "pi-speed-mode" if pnpm else PROJECT
    command = "preview-pnpm-dev-pins" if pnpm else "preview-yarn-dev-pins"
    pins, selectors = (3, 5) if pnpm else (11, 239)
    if mixed:
        require(pnpm)
        project, pins, selectors = "mcp-shell-server", 7, 7
    files = read_files(corpus / project, inventory[project]["files"])
    # This reviewed mixed snapshot has no staged Renovate policy. Only
    # its files are real. Request a dev-only pin rule explicitly.
    raw = (json.dumps({"packageRules": [{"matchDepTypes": ["devDependencies"],
                                         "rangeStrategy": "pin"}]})
           if mixed else files["renovate.json5"])
    manifest, lock = files["package.json"], files["pnpm-lock.yaml" if pnpm else "yarn.lock"]

    def preview(body, graph, config=None, *, selected=False):
        envelope = dict(schema=1, manifest=body, lock=graph)
        args = [binary, command]
        if config is not None:
            args.append("--selected" if selected else "--policy")
            envelope["config"] = config
        data = json.dumps(envelope).encode()
        proc = subprocess.run(args, input=data, env={},
                              capture_output=True, timeout=30, check=True)
        require(not proc.stderr)
        return load(proc.stdout)

    result = preview(manifest, lock)
    require(result["schema"] == 1 and result["pins"] == pins)
    if pnpm:
        identity = "yaml@2.7.0" if mixed else "ws@8.23.4"
        for changed in (*pnpm_peer_mutations(lock, identity), *pnpm_edge_mutations(lock, mixed)):
            try:
                preview(manifest, changed)
            except subprocess.CalledProcessError as error:
                require(error.returncode == 1 and not error.stdout
                        and error.stderr == b"renovo: invalid or unsupported pnpm development pin preview\n")
            else:
                raise ValueError("invalid pnpm peer context or transitive edge accepted")
    source = "package_rule" if mixed else "best_practices"
    scoped, conflict = override_policies(manifest)
    try:
        preview(manifest, lock, json.dumps(conflict))
    except subprocess.CalledProcessError as error:
        require(error.returncode > 0 and not error.stdout)
    else:
        raise ValueError("expected a policy conflict")
    subset = preview(manifest, lock, json.dumps(conflict), selected=True)
    require(subset["pins"] == pins - 1 and subset["excluded_declarations"] == 1)
    require(not subset["full_config_supported"] and subset["policy_source"] == "best_practices")
    require(preview(subset["manifest"], subset["lock"], json.dumps(conflict), selected=True) ==
            dict(subset, pins=0))
    for policy, expected in [(raw, source), ('{"extends":[":pinDevDependencies"]}', "pin_dev_dependencies"),
                             (json.dumps(scoped), "best_practices")]:
        gated = preview(manifest, lock, policy)
        require(gated == dict(result, policy_source=expected, full_config_supported=False))
        require(preview(gated["manifest"], gated["lock"], policy) == dict(gated, pins=0))
    require(preview(result["manifest"], result["lock"]) == dict(result, pins=0))
    if mixed:
        runtime = load(manifest)["dependencies"]
        require(len(runtime) == 5 and load(result["manifest"])["dependencies"] == runtime)
        marker = "    devDependencies:\n"
        require(marker in lock and result["lock"].split(marker)[0] == lock.split(marker)[0])
        require(result["lock"].split("\npackages:")[1:] == lock.split("\npackages:")[1:])
    with tempfile.TemporaryDirectory() as scratch:
        if not pnpm:
            shared_cases(preview, scratch)
        for name, text in (("original.lock", lock), ("preview.lock", result["lock"]),
                           ("subset.lock", subset["lock"])):
            (Path(scratch) / name).write_bytes(text.encode())
        payload = json.dumps(dict(raw=raw, manifest=manifest, pnpm=pnpm, scoped=scoped, conflict=conflict)).encode()
        proc = subprocess.run(
            ["node", "--permission", "--allow-fs-read=.", f"--allow-fs-read={scratch}",
             "--input-type=module", "-e", PROBE], cwd=root, input=payload,
            env=dict(HOME=scratch, PATH=os.environ["PATH"], LOG_LEVEL="fatal", RENOVATE_X_IGNORE_RE2="true"),
            check=True, timeout=300, capture_output=True)
        reference = load(proc.stdout)
    verify_range_ages(binary, manifest, lock, reference["ages"], pnpm=pnpm, mixed=mixed)
    require(reference["fileContent"] == result["manifest"])
    require(reference["subsetContent"] == subset["manifest"])
    require(reference["pins"] == result["pins"] and reference["selectors"] == selectors)
    # The pinned editor supplies the manifest. The candidate lock is a native
    # projection whose selectors/importer were checked above, not a lockfile
    # produced independently by running a package manager.
    for selected, candidate, expected, config in [
        (False, result, reference["fileContent"], raw),
        (True, subset, reference["subsetContent"], json.dumps(conflict)),
    ]:
        args = [binary, command.replace("preview-", "verify-")]
        if selected:
            args.append("--selected")
        envelope = dict(schema=1, manifest=manifest, lock=lock, config=config,
                        candidate_manifest=expected, candidate_lock=candidate["lock"])
        checked = subprocess.run(args, input=json.dumps(envelope).encode(), env={},
                                 capture_output=True, check=True, timeout=30)
        require(not checked.stderr and load(checked.stdout) == dict(
            schema=1, pins=candidate["pins"], excluded_declarations=int(selected),
            full_config_supported=False, repeat_pins=0))
        committed_check(binary, args[1], envelope, checked.stdout, pnpm=pnpm, selected=selected)
        envelope["candidate_manifest"] += " "
        altered = subprocess.run(args, input=json.dumps(envelope).encode(), env={},
                                 capture_output=True, timeout=30)
        require(altered.returncode > 0 and not altered.stdout)
    return dict(revision=REVISION, pins=result["pins"], selectors=reference["selectors"],
                consistent_candidates=2, rejected_candidates=2, committed_candidates=2,
                manifest_match=True, subset_pins=subset["pins"], repeat_pins=0, policy_checks=3, rejected_policies=1, synthetic_sharing_cases=0 if pnpm else 3)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("corpus", type=Path)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--pnpm", action="store_true", help="check both pnpm v9 projects instead")
    args = parser.parse_args()
    try:
        report = compare(args.root, args.binary, args.corpus, pnpm=args.pnpm)
        if args.pnpm:
            report["synthetic_dev_rule"] = compare(args.root, args.binary, args.corpus, pnpm=True, mixed=True)
        print(json.dumps(report, sort_keys=True))
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError):
        sys.exit("Public dev pin comparison failed")

