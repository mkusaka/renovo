"""Compare recursive regex and nested JSON extraction to the pinned Renovate manager."""
import argparse
import json
import os
from pathlib import Path
import subprocess
from compare import unique, require
from groups_oracle import verify

PROBE = """
import {readFileSync} from 'node:fs';
import {extractPackageFile} from './lib/modules/manager/custom/regex/index.ts';
import {extractPackageFile as extractJson} from './lib/modules/manager/custom/jsonata/index.ts';
import {resolveConfigPresets} from './lib/config/presets/index.ts';
const output = [];
for (const {text, manager:explicit, preset, file} of JSON.parse(readFileSync(0, 'utf8'))) {
 const manager = explicit ?? (await resolveConfigPresets({extends:[preset]})).config.customManagers[0];
 const result = manager.customType === 'regex' ? await extractPackageFile(text, file ?? 'x.env', manager)
    : await extractJson(text, 'tools.json', manager);
 output.push((result?.deps ?? []).map(d => [d.depName ?? d.packageName,d.datasource,d.currentValue]));
}
console.log(JSON.stringify(output));
"""


def cases():
    for depth in range(2, 9):
        patterns = ["BEGIN (?<scope>[a-z]+) [^;]+;"]
        patterns.extend(["[a-z]+=[0-9.]+"] * (depth - 2))
        patterns.append("(?<tool>[a-z]+)=(?<currentValue>[0-9.]+)")
        manager = dict(customType="regex", managerFilePatterns=["*.env"], matchStrings=patterns,
                       matchStringsStrategy="recursive", datasourceTemplate="npm",
                       depNameTemplate="{{scope}}/{{tool}}")
        for text in ("outside=3.0.0", "BEGIN one a=1.0.0;", "界 a=1.0.0 BEGIN one a=1.0.0 b=2.3.4; BEGIN two a=1.0.0;"):
            yield dict(text=text, manager=manager)


    one = dict(name="one", pin=dict(version="1.2.3"))
    two = dict(name="two", pin=dict(version="2.3.4"))
    for tools in [[], [dict(packages=[one, two])], [dict(packages=one), dict(packages=two)],
                  [dict(packages=[]), {}, dict(packages=[two, one])]]:
        manager = dict(customType="jsonata", fileFormat="json", managerFilePatterns=["tools.json"],
                       matchStrings=['tools.packages.{"depName":name,"currentValue":pin.version,"datasource":"npm"}'])
        yield dict(text=json.dumps(dict(tools=tools)), manager=manager)


def compare(root, binary):
    verify(root)
    inputs = list(cases())
    annotations = Path(__file__).resolve().parents[1] / "fixtures/oracle/annotations.json"
    profiles = json.loads(annotations.read_bytes(), object_pairs_hook=unique)
    require(len(profiles) == 14 and len({p["preset"] for p in profiles}) == 10)
    inputs.extend(profiles)
    result = subprocess.run(["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
                            cwd=root, input=json.dumps(inputs).encode(), check=True, timeout=240,
                            capture_output=True, env=dict(PATH=os.environ["PATH"], LOG_LEVEL="fatal",
                                                         RENOVATE_X_IGNORE_RE2="true"))
    observed = json.loads(result.stdout, object_pairs_hook=unique)
    count = 0
    for case, expected in zip(inputs, observed, strict=True):
        if "preset" in case:
            kind, path = "regex", case["file"]
            config = dict(extends=[case["preset"]], enabledManagers=["custom.regex"])
            require(expected == [case["expected"]])
        else:
            kind = case["manager"]["customType"]
            path = "x.env" if kind == "regex" else "tools.json"
            config = dict(customManagers=[case["manager"]])
        data = dict(config=json.dumps(config), releases={},
                    files={path: case["text"]})
        proc = subprocess.run([binary, "extract"], input=json.dumps(data).encode(), env={},
                              timeout=30, capture_output=True, check=True)
        items = json.loads(proc.stdout, object_pairs_hook=unique)
        require(not proc.stderr and all(d["manager"] == "custom." + kind for d in items))
        require([[d["name"], d["datasource"], d["current"]] for d in items] == expected)
        count += len(items)
    require(count == 34 + len(profiles))
    return dict(cases=len(inputs), dependencies=count, different=0)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    try:
        print(json.dumps(compare(args.root, args.binary.resolve(strict=True))))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError):
        parser.exit(1, "Recursive extraction comparison failed\n")
