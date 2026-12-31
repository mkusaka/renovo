"""Compare package-rule glob boundaries with a pinned Renovate checkout."""
import argparse
import json
import os
import re
from pathlib import Path
import subprocess

from compare import load, require, unique
from groups_oracle import verify
from provider_inventory import ROOT, fixture_ids, upstream_ids

PROBE = """
import { json } from 'node:stream/consumers';
import { resolveConfigPresets } from './lib/config/presets/index.ts';
import { getConfig } from './lib/config/defaults.ts';
import { applyUpdateConfig } from './lib/workers/repository/updates/flatten.ts';
import { applyPackageRules } from './lib/util/package-rules/index.ts';
import { getManagerConfig, mergeChildConfig } from './lib/config/index.ts';
import { getFilteredFileList } from './lib/workers/repository/extract/file-match.ts';
import { extractPackageFile as extractElm } from './lib/modules/manager/elm/extract.ts';
const { selectors, dependencies, labels, pathCases, managerRows, scopes, switches, valueCases, predicates, elmManifest } = await json(process.stdin);
const defaults = getConfig();
// Native extract exposes the registry identity. Renovate's fetch ignoreDeps
// uses the independently extracted local depName, not packageName.
const elmRows = managerRows.filter(row => row.manager === 'elm');
if (elmRows.length !== 1) throw Error('Unexpected native Elm fixture roster');
const elmRow = elmRows[0];
const elmDeps = extractElm(elmManifest, elmRow.file)?.deps;
if (!elmDeps || elmDeps.length !== 1) throw Error('Unexpected original Elm fixture extraction');
const compiler = elmDeps[0];
if (elmRow.file !== 'elm.json' || elmRow.name !== 'elm/compiler' || elmRow.depName !== 'elm' ||
    compiler.depName !== elmRow.depName || compiler.packageName !== elmRow.name ||
    compiler.datasource !== elmRow.datasource || compiler.currentValue !== elmRow.current ||
    compiler.depType !== 'elm-version') throw Error('Unexpected Elm local/registry identity');
const elmAliases = ['elm', 'elm/compiler'].map(ignored => {
  const config = {groupName:'matrix', elm:{ignoreDeps:[ignored]}};
  const options = getManagerConfig(mergeChildConfig(defaults, config), 'elm');
  return getFilteredFileList(options, [elmRow.file]).length > 0 && !options.ignoreDeps?.includes(compiler.depName);
});
const paths = [];
for (const {manager, files, config} of pathCases) {
  const policy = config.extends ? (await resolveConfigPresets(config)).config : config;
  paths.push(getFilteredFileList(getManagerConfig(mergeChildConfig(defaults, policy), manager), files).sort());
}
const scoped = scopes.map(config => {
  const merged = mergeChildConfig(defaults, config);
  return managerRows.filter(({manager, file, name}) => {
    const options = getManagerConfig(merged, manager);
    if (Object.hasOwn(config[manager], 'enabled') && options.enabled === false) return false;
    const depName = manager === 'elm' ? compiler.depName : name;
    return getFilteredFileList(options, [file]).length > 0 && !options.ignoreDeps?.includes(depName);
  }).map(row => row.manager).sort();
});
const toggles = [];
for (const item of switches) {
  const {config} = await resolveConfigPresets({extends:item.names});
  const merged = mergeChildConfig(mergeChildConfig(item.base, config), item.child);
  toggles.push(managerRows.filter(({manager, file}) => {
    const options = getManagerConfig(mergeChildConfig(defaults, merged), manager);
    return options.enabled === true && getFilteredFileList(options, [file]).length > 0;
  }).map(row => row.manager).sort());
}
const matrix = [];
for (const selector of selectors) {
  const packageRules = [selector.matchJsonata ? {...selector,groupName:'selected'} :
                        {...selector,enabled:false}];
  const matched = [];
  for (const dep of dependencies) {
    const result = await applyPackageRules({ ...dep, packageRules, manager:'npm', datasource:'npm' });
    if (selector.matchJsonata ? result.groupName==='selected' : result.enabled===false) matched.push(dep.packageName);
  }
  matrix.push(matched.sort());
}
const selections = [];
for (const expression of predicates) {
  const packageRules = [{matchJsonata:[expression], groupName:'selected'}];
  const selected = [];
  for (const dep of valueCases) {
    const result = await applyPackageRules({...dep, packageRules, manager:'npm', datasource:'npm'});
    if (result.groupName === 'selected') selected.push(dep.packageFile);
  }
  selections.push(selected.sort());
}
const titles = labels.map(depName => {
  const update = applyUpdateConfig({
    ...getConfig(), depName, packageName:depName, datasource:'npm', manager:'npm',
    packageFile:'package.json', currentValue:'1.0.0', newValue:'1.1.0',
    newVersion:'1.1.0', updateType:'minor', newMajor:1, newMinor:1,
    groupName:'Tools {{depNameSanitized}}', groupSlug:'tool-{{{depNameSanitized}}}'
  });
  return [update.groupName, update.branchName];
});
console.log(JSON.stringify({matrix, titles, paths, scoped, toggles, selections, elmAliases}));
"""
LABELS = ["@scope/core", "@types/react", "react", "@other/lib", "plain-tool"]
CASES = [
    ("root", "package.json", "https://github.com/example/root"),
    ("@scope/core", "web/package.json", "https://github.com/example/core"),
    ("@scope/tools", "web/tools/package.json", "https://github.com/example/web/tools"),
    ("other", "web/.private/package.json", "https://gitlab.com/example/other"),
    ("@other/lib", ".ci/package.json", None),
    ("foo-ui", "apps/foo-client/package.json", "https://github.com/example/foo-ui"),
    ("bar-ui", "apps/bar-client/src/package.json", "https://github.com/example/bar-ui"),
    ("bar-api", "apps/bar-server/package.json", "https://github.com/example/bar-api"),
]
CASES += [(name, f"hosts/{name}/package.json", f"https://{host}/org/github") for name, host in [
    ("hosted", "codeberg.org"), ("floe", "codefloe.com"), ("gitea", "gitea.com"),
    ("self", "github.example.org"), ("none", "example.org"), ("azure", "github.visualstudio.com"),
    ("nested", "gitlab-forgejo-gitea.example.org"), ("bucket", "bitbucket-github.example.org"),
    ("enterprise", "gitlab.internal:8080"), ("ipv6", "[::1]"),
    ("ado", "dev.azure.com"), ("legacy", "bitbucket.visualstudio.com"),
    ("cloud", "bitbucket.org"), ("cloud-port", "bitbucket.com:8443"),
    ("server", "gitlab.bitbucket.org"), ("unrelated", "dev.azure.com.example.org"),
]]
SELECTORS = [
    {"matchFileNames": ["*.json"]},
    {"matchFileNames": ["*"]},
    {"matchFileNames": ["!*"]},
    {"matchFileNames": ["**/package.json", "!web/*/package.json"]},
    {"matchFileNames": ["web/**/package.json", "!**/.private/**"]},
    {"matchFileNames": ["!web/?ools/package.json"]},
    {"matchFileNames": ["{web,.ci}/package.json"]},
    {"matchFileNames": ["**/@(package.json|Cargo.toml)"]},
    {"matchFileNames": ["@(WEB|.ci)/package.json"]},
    {"matchFileNames": ["web/**/@(package.json|yarn.lock)"]},
    {"matchFileNames": ["**/package.json", "!@(web|.ci)/**"]},
    {"matchFileNames": ["web/**/package.json", "!**/@(tools|.private)/**"]},
    {"matchFileNames": ["!**/@(tools|.private)/**", "!.ci/**"]},
    {"matchFileNames": [r"\@(web|.ci)/package.json"]},
    {"matchFileNames": [r"/^web\/(tools|\.private)\/package\.json$/"]},
    {"matchFileNames": ["apps/@(FOO|bar)-client/**"]},
    {"matchFileNames": ["apps/**", "!apps/@(foo|bar)-client/**"]},
    {"matchFileNames": ["apps/bar-@(client|server)/**"]},
    {"matchFileNames": ["apps/b@(ar|az)-client/**"]},
    {"matchFileNames": ["**/package.@(json|toml)"]},
    {"matchFileNames": ["**/p@(ack|ost)age.json"]},
    {"matchFileNames": ["web/.@(private|test)/**"]},
    {"matchFileNames": ["!apps/bar-@(server|test)/**"]},
    {"matchPackageNames": ["@scope/@(CORE|tools)", "!@scope/tools"]},
    {"matchPackageNames": ["!@(foo|bar)-ui"]},
    {"matchDepNames": ["@(foo|bar)-ui"]},
    {"matchDepNames": ["@other/@(lib|cli)", "@scope/core"]},
    {"matchCurrentValue": "@(1.0.0|2.0.0)"},
    {"matchCurrentValue": "!@(1.0.0|2.0.0)"},
    {"matchCurrentValue": "1.@(0|1).0"},
    {"matchCurrentValue": "v@(1.0.0|2.0.0)"},
    {"matchManagers": ["@(NPM|cargo)"]},
    {"matchManagers": ["!@(npm|cargo)"]},
    {"matchDatasources": ["@(npm|crate)"]},
    {"matchDatasources": ["!@(npm|crate)"]},
    {"matchDepTypes": ["@(dependencies|devDependencies)"]},
    {"matchDepTypes": ["!@(dependencies|devDependencies)"]},
    {"matchPackageNames": ["@scope*"]},
    {"matchPackageNames": ["@SCOPE/*", "!@scope/tools"]},
    {"matchPackageNames": ["*", "!/^@other/"]},
    {"matchDepNames": ["*core"]},
    {"matchDepNames": ["*/core"]},
    {"matchFileNames": ["@(web|apps)/@(tools|.private)/package.@(json|toml)"]},
    {"matchFileNames": ["!@(web|apps)/@(tools|.private)/package.@(json|toml)"]},
    {"matchPackageNames": ["@(@scope|@other)/@(core|lib)"]},
    {"matchCategories": ["@(JS|rust)"]},
    {"matchCategories": ["!@(JS|rust)"]},
    {"matchSourceUrls": ["https://@(github.com|gitlab.com)/example/@(core|other)"]},
    {"matchSourceUrls": ["!https://github.com/example/@(foo|bar)-ui"]},
    {"matchSourceUrls": ["https://github.com/*"]},
    {"matchSourceUrls": ["https://github.com/EXAMPLE/*"]},
    {"matchSourceUrls": ["https://github.com/**", "!**/core"]},
    {"matchSourceUrls": ["!https://github.com/example/*"]},
    {"matchSourceUrls": ["*"], "matchFileNames": ["web/*/package.json"]},
    {"matchSourceUrls": ["!/^https:\\/\\/gitlab/"], "matchPackageNames": ["*"]},
]


SELECTORS.extend({"matchJsonata": [expr]} for expr in (
    "sourceUrl = 'https://github.com/example/core'",
    "$contains(sourceUrl,'github.com/example/')",
    "$lowercase(sourceUrl)='https://github.com/example/core'",
    "$uppercase(sourceUrl)='HTTPS://GITHUB.COM/EXAMPLE/CORE'",
    "$substringAfter(sourceUrl,'github.com/')='example/core'",
    "$substringBefore(sourceUrl,'/example/')='https://github.com'",
    "$substring(sourceUrl,-4)='core'",
    "$split(sourceUrl,'/')[-2]='example'",
    "$count($split(sourceUrl,'/'))=5",
    "sourceUrl in ['https://github.com/example/root','https://gitlab.com/example/other']",
    "$matchRegexOrGlob(sourceUrl,'https://github.com/example/*')",
    "$matchRegexOrGlob(sourceUrl,['https://github.com/**','!**/core'])",
    "$matchRegexOrGlob(sourceUrl,'!https://gitlab.com/**')",
    "$detectPlatform(sourceUrl) = 'github' and $matchRegexOrGlob(sourceUrl,'**/example/**')",
    "'js' in categories and manager = 'npm'",
    "'JS' in categories",
    "$not('js' in categories)",
    "$matchRegexOrGlob(categories,['JS','!rust'])",
    "$matchRegexOrGlob(categories,['*','!js'])",
    "$not($matchRegexOrGlob(categories,'js'))",
    "$substring(packageFile, 0, 4) = 'web/'",
    "$substring(packageFile, -12) = 'package.json'",
    "$substring(packageFile, -12, 7) = 'package'",
    "$substring(depName, -99, 2) = 'ba'",
    "$substring(depName, 0, 0) = 'bar'",
    "$substring(packageName, 7) = 'core'",
    "$substring(depType, 0, 3) = 'dep' and $substring(currentValue, -1) = '0'",
    "$substringBefore(packageFile, '/') = 'web'",
    "$substringAfter(packageFile, '/') = 'package.json'",
    "$substringBefore(depName, '/') = '@scope'",
    "$substringAfter(packageName, '/') = 'core'",
    "$substringAfter(currentValue, '.') = '0.0'",
    "$substringAfter(depType, 'pend') = 'encies'",
    "$split(packageFile, '/')[0] = 'web'",
    "$matchRegexOrGlob(depName, '@SCOPE/*')",
    "$matchRegexOrGlob(packageName,'@(@scope|@other)/@(core|lib)')",
    "$matchRegexOrGlob(packageName,['@scope/*','!@scope/@(core|lib)'])",
    "$matchRegexOrGlob(packageFile,'@(web|apps)/@(tools|.private)/package.@(json|toml)')",
    "$matchRegexOrGlob(categories,'@(JS|rust)')",
    "$matchRegexOrGlob(sourceUrl,'https://@(github.com|gitlab.com)/example/@(core|other)')",
    "$matchRegexOrGlob(packageName, ['@scope/*', '!@scope/tools'])",
    "$matchRegexOrGlob(packageName, ['!@scope/*', '!bar-*'])",
    "$matchRegexOrGlob(packageFile, 'web/*/package.json')",
    "$matchRegexOrGlob(packageFile, ['**/package.json','!web/**'])",
    "$matchRegexOrGlob(depName, '/^FOO/i')",
    "$matchRegexOrGlob(depName, ['*-ui','!/^bar/'])",
    "$matchRegexOrGlob(depType, 'dev*') or $matchRegexOrGlob(depName, 'bar-*')",
    "$not($matchRegexOrGlob(packageFile, 'web/**'))",
    "$matchRegexOrGlob(currentValue,'1.*') and manager = 'npm'",
    "$lowercase(packageName) = '@scope/core'",
    "$uppercase(depName) = 'FOO-UI'",
    "$uppercase(depName) = 'Foo-UI'",
    "$uppercase(packageFile) = 'WEB/PACKAGE.JSON'",
    "$lowercase(depType) = 'dependencies' and $length(depName) = 4",
    "$length(packageFile) = 16",
    "$count($split(packageFile,'/')) = 3",
    "$count($split(currentValue,'.')) = 3",
    "$count($split(packageName,'/')) = 1",
    "$split(packageFile, '/')[-1] = 'package.json'",
    "$split(packageFile, '/')[-2] = 'web'",
    "$split(packageFile, '/')[-3] = 'apps'",
    "$split(depName, '/')[-1] = 'core'",
    "$split(depType, 'pend')[-1] = 'encies'",
    "$split(depName, '/')[1] = 'core'",
    "$split(packageName, '-')[0] = 'foo'",
    "$split(currentValue, '.')[2] = '0' and manager = 'npm'",
    "$split(packageFile,'/')[3]='package.json'",
    "$split(depType, 'pend')[0]='de'",
    "$contains(packageName, 'core')",
    "$contains(packageName, 'Core')",
    "$not($contains(packageName, 'core'))",
    "$not(depName in ['@scope/core','hosted']) and manager = 'npm'",
    "$not(depType = 'dependencies') or packageFile = 'package.json'",
    "$not(currentValue != '1.0.0')",
    "$contains(packageFile,'web/') and $contains(currentValue,'.0.')",
    "$contains(depType,'pend') and $contains(depName,'@scope/')",
    "manager != 'npm'",
    "datasource!='npm'",
    "depType != 'devDependencies' and currentValue = '1.0.0'",
    "packageName != '@scope/core' or depName != '@scope/core'",
    "currentValue != '1.0.0'",
    "packageFile != 'package.json'",
    "currentValue = '1.0.0'",
    "currentValue = '1.1.0'",
    "currentValue in ['1.0.0','0.9.0'] and $detectPlatform(sourceUrl) = 'github'",
))
SELECTORS.extend({"matchJsonata": [f"$detectPlatform(sourceUrl) = '{platform}'"]}
                 for platform in ("github", "gitlab", "gitea", "forgejo", "azure", "bitbucket", "bitbucket-server"))
SELECTORS.append({"matchJsonata": [
    "manager = 'npm' and $detectPlatform(sourceUrl) = 'gitlab'",
    "$detectPlatform(sourceUrl) = 'forgejo' and packageName = 'hosted'"
]})


DIRECTORIES = [
    "", "apps/", "apps/tools/", "apps/.hidden/", "apps/vendor/", "apps/vendor/src/",
    "apps/.cache/", "apps/dev/", "apps/.ci/vendor/", "Apps/", "src/", "src/vendor/",
    "vendor/", "vendor/.dir/", "vendor/src/", "Vendor/", "notvendor/", ".cache/",
    ".hidden/vendor/", ".dir/vendor/.nested/", ".ci/", ".ci/tools/", "other/",
    "other/.cache/", "other/vendor/", "node_modules/", "apps/node_modules/child/",
    "apps/.hidden/bower_components/", "Node_Modules/", "my_node_modules/",
]


def path_cases():
    cases = []
    for manager, sibling in [("npm", "bun"), ("bun", "nuget"), ("nuget", "npm")]:
        filename = "App.csproj" if manager == "nuget" else "package.json"
        files = [directory + filename for directory in DIRECTORIES]
        root = {"includePaths": ["apps/**"], "ignorePaths": ["vendor/"]}
        for config in [
            {}, {"ignorePaths": []}, {manager: {"ignorePaths": []}}, {sibling: {"ignorePaths": []}},
            {"ignorePaths": ["vendor/"]}, {"ignorePaths": ["vendor/*"]},
            {"ignorePaths": ["**/vendor/**"]}, {"ignorePaths": ["**/.cache/**", "tools/"]},
            {"includePaths": [filename]}, {"includePaths": [filename.upper()]},
            {"includePaths": ["apps/*"]}, {"includePaths": ["**/" + filename]},
            root, {**root, manager: {"ignorePaths": []}},
            {**root, manager: {"includePaths": []}},
            {**root, manager: {"includePaths": [], "ignorePaths": []}},
            {**root, manager: {"ignorePaths": [".cache/"]}},
            {**root, manager: {"includePaths": ["other/**"]}},
            {**root, sibling: {"includePaths": [], "ignorePaths": []}},
        ]:
            cases.append(dict(manager=manager, files=files, config=config))
        directories = [
            "node_modules", "nested/bower_components", "vendor", "examples", "__fixtures__",
            ".mise/locks", "nested/.config/mise/locks", "__tests__", "test", ".hidden/tests",
            "Test", "TESTS", "testing", "notvendor", "src", "src/.mise/locker",
        ]
        for override in [{}, {"ignorePaths": []}, {manager: {"ignorePaths": []}},
                         {sibling: {"ignorePaths": []}}]:
            cases.append(dict(manager=manager, files=[f"{d}/{filename}" for d in directories],
                              config={"extends": [":ignoreModulesAndTests"], **override}))
    return cases


def compare_paths(binary, expected):
    total = 0
    for case, retained in zip(path_cases(), expected, strict=True):
        manager = case["manager"]
        snapshot = {"config": json.dumps(case["config"]), "files": {}, "releases": {}}
        for i, path in enumerate(case["files"]):
            package = f"widget{i}"
            if manager == "nuget":
                body = (f'<Project><ItemGroup><PackageReference Include="{package}" '
                        'Version="1.0.0"/></ItemGroup></Project>')
                datasource = "nuget"
            else:
                body = json.dumps({"dependencies": {package: "1.0.0"}})
                datasource = "npm"
                if manager == "bun":
                    snapshot["files"][path.removesuffix("package.json") + "bun.lock"] = ""
            snapshot["files"][path] = body
            snapshot["releases"][f"{datasource}:{package}"] = ["1.1.0"]
        proc = subprocess.run([binary, "plan"], input=json.dumps(snapshot).encode(),
                              env={}, capture_output=True, timeout=15, check=True)
        report = load(proc.stdout)
        require(not report["warnings"] and report["dependencies"] == len(case["files"]))
        deps = [u["dep"] for g in report["groups"] for j in g["jobs"] for u in j["updates"]]
        require(all(dep["manager"] == manager for dep in deps))
        require(sorted(dep["file"] for dep in deps) == retained)
        total += len(case["files"])
    return total


def manager_cases(binary):
    # The intersection is independently derived from the pinned tree and
    # the checked-in native fixture contract. Keep it sorted for Rust lookup.
    upstream = upstream_ids((ROOT / "docs/upstream.md").read_text(encoding="utf-8"), "Manager")
    names = sorted(upstream & fixture_ids(ROOT)["Manager"])
    table = (ROOT / "src/planner/config/managers.rs").read_text(encoding="utf-8")
    require(len(names) == 117 and re.findall(r'^    "([^"]+)",$', table, re.M) == names)
    snapshot = load((ROOT / "fixtures/provider-matrix.json").read_bytes())
    proc = subprocess.run([binary, "extract"], input=json.dumps(snapshot).encode(),
                          env={}, capture_output=True, timeout=20, check=True)
    # Unlike plan and the reference probe, extract returns a bare array.
    deps = json.loads(proc.stdout, object_pairs_hook=unique)
    require(isinstance(deps, list) and all(isinstance(dep, dict) for dep in deps))
    rows = {d["manager"]: d for d in deps}
    require(len(deps) == len(rows) == 123 and set(names) <= rows.keys())
    selected = [dict(rows[name]) for name in names]
    # The actual Elm source extractor in PROBE independently verifies this
    # local identity against the exact fixture bytes and registry identity.
    elm = next(row for row in selected if row["manager"] == "elm")
    require(elm["file"] == "elm.json" and elm["name"] == "elm/compiler"
            and elm["datasource"] == "github-tags"
            and elm["current"] == load(snapshot["files"][elm["file"]].encode())["elm-version"])
    elm["depName"] = "elm"
    scopes = []
    for offset in range(6):
        config = {"ignorePaths": ["**"], "ignoreDeps": ["unused-root-name"]}
        for i, row in enumerate(selected):
            options = [
                {"ignorePaths": []},
                {"ignorePaths": [], "includePaths": ["absent/**"]},
                {"ignorePaths": [], "ignoreDeps": [row.get("depName", row["name"])]},
                {"ignorePaths": [row["file"]]},
                {"ignorePaths": [], "enabled": False},
                {"ignorePaths": [], "enabled": True},
            ]
            config[row["manager"]] = options[(i + offset) % len(options)]
        scopes.append(config)
    return snapshot, selected, scopes


def compare_managers(binary, snapshot, scopes, expected):
    for config, retained in zip(scopes, expected, strict=True):
        # This explicit Bundler strategy is part of the native matrix.
        plan = {**config, "groupName": "matrix",
                "packageRules": [{"matchManagers": ["bundler"], "rangeStrategy": "bump"}]}
        body = {**snapshot, "config": json.dumps(plan)}
        proc = subprocess.run([binary, "plan"], input=json.dumps(body).encode(),
                              env={}, capture_output=True, timeout=20, check=True)
        report = load(proc.stdout)
        require(report["dependencies"] == 123 and not report["warnings"])
        kept = [u["dep"]["manager"] for g in report["groups"] for j in g["jobs"] for u in j["updates"]]
        require(sorted(kept) == retained)
    retained = sorted(key for key in scopes[0] if key not in {"ignorePaths", "ignoreDeps"})
    require(sorted(manager for row in expected for manager in row) == sorted(retained * 2))


def switch_cases(rows):
    names = [":npm", ":docker", ":gomod", ":meteor", ":enablePreCommit"]
    base = {row["manager"]: {"enabled": False} for row in rows}
    for preset in names:
        yield dict(base=base, names=[preset], child={})
    yield dict(base=base, names=names, child={"dockerfile": {"enabled": False}})
    hidden = {**base, "ignorePaths": ["**"]}
    yield dict(base=hidden, names=names, child={})
    yield dict(base=hidden, names=names + [":includeNodeModules"], child={})
    # The disable preset includes CircleCI. The enable preset does not.
    active = {**base, "circleci": {"enabled": True}, "npm": {"enabled": True}}
    yield dict(base=active, names=[":docker", "docker:disable"], child={})
    yield dict(base=active, names=["docker:disable", ":docker"], child={})
    yield dict(base=active, names=["docker:disable"], child={"circleci": {"enabled": True}})


def compare_switches(binary, snapshot, rows, expected):
    # A disabled base makes a missing enable observable even for managers
    # which would be on by default. Keep local catalog lookup offline.
    singles = [["npm"], ["docker-compose", "dockerfile"], ["gomod"], ["meteor"], ["pre-commit"]]
    all_on = sorted(manager for group in singles for manager in group)
    require(expected == singles + [
        [m for m in all_on if m != "dockerfile"], [], all_on,
        ["npm"], ["docker-compose", "dockerfile", "npm"], ["circleci", "npm"],
    ])
    for case, retained in zip(switch_cases(rows), expected, strict=True):
        config = {"extends": ["local:base", *case["names"]], **case["child"],
                  "enabledManagers": [row["manager"] for row in rows]}
        body = {**snapshot, "config": json.dumps(config),
                "presets": {"local:base": json.dumps(case["base"])}}
        result = subprocess.run([binary, "plan"], input=json.dumps(body).encode(),
                                env={}, capture_output=True, timeout=20, check=True)
        report = load(result.stdout)
        require(report["dependencies"] == 123 and not report["warnings"])
        kept = [u["dep"]["manager"] for g in report["groups"] for j in g["jobs"] for u in j["updates"]]
        require(sorted(kept) == retained)


def probe_failure(stderr):
    # Never copy a command, a stack trace, or a configuration value to CI.
    for category in (b"EAGAIN", b"ERR_ACCESS_DENIED", b"ERR_MODULE_NOT_FOUND",
                     b"SyntaxError", b"TypeError", b"RangeError", b"ReferenceError"):
        if category in stderr:
            return category.decode("ascii")
    return "unclassified"


PREDICATES = (
    "currentValue='1.0.0'", "currentValue='1.0.1'", "currentValue='9.0.0'",
    "currentValue in ['1.0.1','2.0.0','2.1.3-beta.1']",
    "currentValue='1.0.0' and depType='dependencies'",
    "currentValue='1.0.0' and depType='devDependencies'",
    "manager='npm' and currentValue='2.0.0' or currentValue='1.0.0'",
    "currentValue='v1.0.0'", "depName='demo' and currentValue in ['1.2.0','2.1.3']",
)
VALUE_CASES = [
    dict(depName="demo", packageName="demo", currentValue=value, depType=role,
         packageFile=f"case-{index}/{role}/package.json")
    for index, value in enumerate(("1.0.0", "1.0.1", "1.2.0", "2.0.0", "2.1.3", "2.1.3-beta.1"))
    for role in ("dependencies", "devDependencies")
]


def compare_values(binary, selections):
    files = {dep["packageFile"]: json.dumps({dep["depType"]: {"demo": dep["currentValue"]}})
             for dep in VALUE_CASES}
    require(len(selections) == len(PREDICATES))
    for expr, selected in zip(PREDICATES, selections, strict=True):
        config = dict(groupName="base", separateMajorMinor=False, packageRules=[dict(groupName="selected", matchJsonata=[expr])])
        body = dict(files=files, config=json.dumps(config), releases={"npm:demo": ["3.0.0"]})
        proc = subprocess.run([binary, "plan"], input=json.dumps(body).encode(), env={},
                              capture_output=True, check=True, timeout=20)
        report = load(proc.stdout)
        require(not report["warnings"] and report["dependencies"] == len(files))
        pairs = [(g["name"], u["dep"]["file"]) for g in report["groups"]
                 for j in g["jobs"] for u in j["updates"]]
        require(sorted(path for _, path in pairs) == sorted(files))
        require(all(group in ("base", "selected") for group, _ in pairs))
        require(sorted(path for group, path in pairs if group == "selected") == selected)
    return len(files) * len(selections)


def reference(root, rows, scopes, elm_manifest):
    verify(root)
    deps = [dict(packageFile=file, sourceUrl=source, packageName=name, depName=name,
                 depType="dependencies", categories=["js"], currentValue="1.0.0")
            for name, file, source in CASES]
    result = subprocess.run(
        ["node", "--permission", "--allow-fs-read=.", "--input-type=module", "-e", PROBE],
        cwd=root, input=json.dumps(dict(selectors=SELECTORS, dependencies=deps, labels=LABELS,
                                        valueCases=VALUE_CASES, predicates=PREDICATES,
                                        switches=list(switch_cases(rows)),
                                        pathCases=path_cases(), managerRows=rows, scopes=scopes, elmManifest=elm_manifest)).encode(),
        capture_output=True, check=False, timeout=300,
        env={"PATH": os.environ["PATH"], "RENOVATE_X_IGNORE_RE2": "true", "LOG_LEVEL": "fatal"},
    )
    if result.returncode:
        raise SystemExit(f"Matcher reference failed ({probe_failure(result.stderr)})")
    return load(result.stdout)



def compare_elm_aliases(binary, snapshot, expected):
    # Both directions are required. The registry package name is still the
    # release lookup key; it must not act as the local ignoreDeps spelling.
    require(expected == [False, True])
    files = {"elm.json": snapshot["files"]["elm.json"]}
    releases = {"github-tags:elm/compiler": snapshot["releases"]["github-tags:elm/compiler"]}
    current = load(files["elm.json"].encode())["elm-version"]
    target, = releases["github-tags:elm/compiler"]
    for ignored, visible in zip(("elm", "elm/compiler"), expected, strict=True):
        config = dict(groupName="matrix", elm=dict(ignoreDeps=[ignored]))
        proc = subprocess.run([binary, "plan"], input=json.dumps(dict(files=files, releases=releases,
            config=json.dumps(config))).encode(), env={}, capture_output=True, timeout=20, check=True)
        report = load(proc.stdout)
        require(report["dependencies"] == 1 and not report["warnings"])
        groups = report["groups"]
        updates = [u for g in groups for j in g["jobs"] for u in j["updates"]]
        if visible:
            group, = groups
            require(group["name"] == "matrix")
            update, = updates
            require(update == dict(dep=dict(manager="elm", datasource="github-tags", name="elm/compiler",
                                            file="elm.json", current=current), next=target))
        else:
            require(not groups and not updates)
    return len(expected)


def native(binary, selector):
    effect = dict(groupName="selected") if "matchJsonata" in selector else dict(enabled=False)
    snapshot = {
        "config": json.dumps({"packageRules": [{**selector, **effect}]}),
        "files": {path: json.dumps({"dependencies": {name: "1.0.0"}}) for name, path, _ in CASES},
        "releases": {"npm:" + name: ["1.1.0"] for name, _, _ in CASES},
        "sources": {"npm:" + name: source for name, _, source in CASES},
    }
    proc = subprocess.run([binary, "plan"], input=json.dumps(snapshot).encode(),
                          env={}, capture_output=True, timeout=15, check=True)
    result = load(proc.stdout)
    require(not result["warnings"] and result["dependencies"] == len(CASES))
    kept = [u["dep"]["name"] for g in result["groups"] for j in g["jobs"] for u in j["updates"]]
    names = {name for name, _, _ in CASES}
    require(len(set(kept)) == len(kept) and set(kept) <= names)
    if "matchJsonata" in selector:
        require(len(kept) == len(names))
        return sorted(u["dep"]["name"] for g in result["groups"] if g["name"] == "selected"
                      for j in g["jobs"] for u in j["updates"])
    return sorted(names - set(kept))


def compare_labels(binary, titles):
    expected = {}
    for name, (title, branch) in zip(LABELS, titles, strict=True):
        require(branch.startswith("renovate/tool-"))
        label = title + " [" + branch.removeprefix("renovate/") + "]"
        expected.setdefault(label, []).append(name)
    snapshot = {
        "config": json.dumps({"groupName": "Tools {{depNameSanitized}}",
                              "groupSlug": "tool-{{{depNameSanitized}}}"}),
        "files": {"package.json": json.dumps({"dependencies": dict.fromkeys(LABELS, "1.0.0")})},
        "releases": {"npm:" + name: ["1.1.0"] for name in LABELS},
    }
    proc = subprocess.run([binary, "plan"], input=json.dumps(snapshot).encode(),
                          env={}, capture_output=True, timeout=15, check=True)
    result = load(proc.stdout)
    require(not result["warnings"] and result["dependencies"] == len(LABELS))
    require(len(result["groups"]) == len(expected) == 4)
    for group in result["groups"]:
        names = sorted(u["dep"]["name"] for j in group["jobs"] for u in j["updates"])
        require(names == sorted(expected.pop(group["name"])))
    require(not expected)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, required=True)
    args = parser.parse_args()
    snapshot, rows, scopes = manager_cases(args.binary)
    report = reference(args.root, rows, scopes, snapshot["files"]["elm.json"])
    compare_switches(args.binary, snapshot, rows, report["toggles"])
    print(f'{len(report["toggles"])} manager preset combinations match')
    compare_managers(args.binary, snapshot, scopes, report["scoped"])
    print(f"{len(rows) * len(scopes)} scoped manager decisions match")
    print(f'{compare_elm_aliases(args.binary, snapshot, report["elmAliases"])} Elm local/registry ignoreDeps identity controls match')
    expected = report["matrix"]
    require(len(expected) == len(SELECTORS))
    mismatches = [i for i, rule in enumerate(SELECTORS) if native(args.binary, rule) != expected[i]]
    if mismatches:
        print("mismatched selector indexes", mismatches)
        return 1
    print(f'{compare_values(args.binary, report["selections"])} current-value decisions match')
    compare_labels(args.binary, report["titles"])
    print(f'{compare_paths(args.binary, report["paths"])} file filter decisions match')
    print(f"{len(CASES) * len(SELECTORS)} package-rule decisions and {len(LABELS)} labels match")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
