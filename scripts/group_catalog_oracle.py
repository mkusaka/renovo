"""Audit npm minor grouping across every static group preset at the reviewed pin."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

from compare import load, normalize, require
from groups_oracle import verify

# Keep this explicit so a new or removed static preset requires review.
NAMES = """all allApollographql allDigest allNonMajor apiPlatform atlaskit boto codemirror
commander definitelyTyped dotNetCore drupal-core flyway fortawesome fusionjs
githubArtifactActions glimmer googleapis goOpenapi gradle hibernateCommons
hibernateCore hibernateOgm hibernateValidator illuminate java jekyllEcosystem
jestPlusTSJest jestPlusTypes jsTest jsTestNonMajor jsUnitTest jsUnitTestNonMajor
jwtFramework linters micrometer nodeJs nodeJsWithTypes phpstan pnpm polymer postcss
primer pulumi puppeteer react recommended remark resilience4j rubyOmniauth
rubyOnRails socketio springAmqp springAndroid springBatch springBoot springCloud
springCore springData springHateoas springIntegration springKafka springLdap
springMobile springOsgi springRestDocs springRoo springScala springSecurity
springSession springShell springSocial springStatemachine springWebflow springWs
stylelint symfony test testNonMajor unitTest unitTestNonMajor vite vitePlus""".split()
HELD = {"gradle", "nodeJs", "recommended"}
PACKAGES = """widget react typescript jest vitest @types/react vite eslint @apollo/client
@pulumi/aws @babel/core postcss commander socket.io ts-jest puppeteer stylelint
@types/node @primer/react @fortawesome/fontawesome-svg-core @atlaskit/avatar
remark-parse @codemirror/view @glimmer/component @vitejs/plugin-react @types/jest
@types/socket.io""".split()

PROBE = """
import {readFileSync} from 'node:fs';
import {presets} from './lib/config/presets/internal/group.preset.ts';
import {presets as selectors} from './lib/config/presets/internal/packages.preset.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
import {getConfig} from './lib/config/defaults.ts';
import {mergeChildConfig} from './lib/config/utils.ts';
import {applyPackageRules} from './lib/util/package-rules/index.ts';
const {names,packages} = JSON.parse(readFileSync(0,'utf8'));
const available = Object.keys(presets).filter(k=>k!=='monorepos'&&!k.endsWith('Monorepo'));
const selections = {};
for (const id of names) {
  const {config} = await resolveConfigPresets({extends:['group:'+id]});
  const opts = mergeChildConfig({...getConfig(),errors:[],warnings:[]},config);
  const row = {};
  for (const name of packages) {
    const policy = await applyPackageRules({...opts,manager:'npm',datasource:'npm',
      packageFile:'package.json',depType:'dependencies',depName:name,packageName:name,
      currentValue:'1.0.0',newValue:'1.1.0',newVersion:'1.1.0',newMajor:1,newMinor:1,updateType:'minor'});
    row[name] = [policy.groupName??null,policy.groupSlug??null];
  }
  selections[id] = row;
}
const packageSelectors = Object.fromEntries(Object.entries(selectors).map(
  ([id,{description,overrideDescription,...rule}]) => ['packages:'+id,rule]));
const groups = Object.fromEntries(names.map(name => ['group:'+name,presets[name]]));
const message = presets.nodeJs.packageRules;
if (message.length !== 1 || message[0].commitMessageTopic !== 'Node.js' ||
    Object.keys(message[0]).some(key => !key.startsWith('match') && key !== 'commitMessageTopic')) {
  throw Error('Unexpected Node.js parent');
}
console.log(JSON.stringify({available,selections,packageSelectors,groups},
  (key,value) => ['description','overrideDescription'].includes(key) ? undefined : value));
"""


def snapshot(preset):
    keys = ["npm:" + name for name in PACKAGES]
    return dict(files={"package.json": json.dumps({"dependencies": dict.fromkeys(PACKAGES, "1.0.0")})},
                config=json.dumps({"extends": ["group:" + preset]}),
                sources=dict.fromkeys(keys), releases=dict.fromkeys(keys, ["1.1.0"]))


def assignments(report):
    groups, warnings = normalize(report, reference=False, require_checked_files=True)
    require(not warnings and report["dependencies"] == len(PACKAGES))
    observed = {}
    labels = set()
    for (label, updates), count in groups.items():
        require(label not in labels)
        labels.add(label)
        require(count == 1 and updates)
        for manager, source, name, current, path, target in updates:
            require((manager, source, current, path, target) ==
                    ("npm", "npm", "1.0.0", "package.json", "1.1.0"))
            require(name not in observed)
            observed[name] = label
    require(set(observed) == set(PACKAGES))
    return observed


def native(binary, preset):
    result = subprocess.run([binary, "plan"], env={}, timeout=30, capture_output=True,
                            input=json.dumps(snapshot(preset)).encode())
    if preset in HELD:
        require(result.returncode == 1 and not result.stdout and
                result.stderr == b"renovo: invalid or unsupported config\n")
        return None
    require(result.returncode == 0 and not result.stderr)
    return assignments(load(result.stdout))


def compare(root, binary):
    verify(root)
    names = sorted(set(NAMES) - HELD)
    require(len(names) == 80 and len(NAMES) == 83 and len(set(PACKAGES)) == 27)
    result = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, capture_output=True, check=True, timeout=300,
        input=json.dumps(dict(names=names, packages=PACKAGES)).encode(),
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"})
    reference = load(result.stdout)
    data = json.dumps(reference["packageSelectors"], sort_keys=True, separators=(",", ":")).encode()
    require(hashlib.sha256(data).hexdigest() ==
            "98f86661b3276c899bb1bb7af2c0035c0e5857f6296015ea146b8b8b7e2e9fd0")
    groups = json.dumps(reference["groups"], sort_keys=True, separators=(",", ":")).encode()
    require(hashlib.sha256(groups).hexdigest() ==
            "e11c644ca861503c6151f922ca94408c857e924eb7f3eb0463bdff51f6dd05a6")
    require(sorted(reference["available"]) == sorted(NAMES))
    require(sorted(reference["selections"]) == names)
    positives = set()
    for preset in NAMES:
        observed = native(binary, preset)
        if observed is None:
            continue
        selectors = reference["selections"][preset]
        require(set(selectors) == set(PACKAGES))
        partitions = {}
        for name, (title, slug) in selectors.items():
            if title:
                positives.add(preset)
            label = title or "npm:" + name
            # Existing native preset names do not always include the slug.
            # A rendered suffix must still belong to this upstream group.
            allowed = {label}
            if title and slug:
                allowed.add(f"{title} [{slug}]")
            require(observed[name] in allowed)
            require(partitions.setdefault((label, slug), observed[name]) == observed[name])
    return dict(presets=len(names), held=len(HELD), assignments=len(names) * len(PACKAGES),
                positive_presets=len(positives))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        sys.exit("Group catalog comparison failed")
