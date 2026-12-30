"""Exercise Cargo workspace package defaults and inherited platform edges offline."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tarfile
from tempfile import TemporaryDirectory

from cargo_graph_oracle import approval, check_proposal, disposable_branch, reference
from cargo_resolution_oracle import ALTERNATE, ROLE_SETS, approvals, resolve
from compare import REVISION, load, require

ROOT = """[workspace]
resolver = "3"
members = ["apps/*"]
default-members = ["apps/a"]
exclude = ["apps/docs"]

[workspace.package]
version = "1.0.0"
edition = "2024"

[workspace.dependencies]
tool = "1.0.0"
widget = { version = "1.0.0", features = ["shared"] }
"""
MEMBERS = {
    "apps/a/Cargo.toml": """[package]
name = "alpha"
version.workspace = true
edition.workspace = true

[target.'cfg(unix)'.dependencies]
widget = { workspace = true, features = ["fast"], optional = true }
""",
    "apps/b/Cargo.toml": """[package]
name = "beta"
version = { workspace = true }
edition = "2021"

[dependencies]
widget = { workspace = true }

[target.'cfg(target_arch = "wasm32")'.dev-dependencies]
tool.workspace = true
tool.features = ["test-hooks"]
""",
}
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"


def duplicate_member():
    return MEMBERS["apps/b/Cargo.toml"].replace('name = "beta"', 'name = "alpha"')


def without_tool(manifest):
    # Cargo resolves inherited aliases against the owning workspace.
    return manifest.replace("tool = ", "other = ", 1)


def metadata(root_manifest, required):
    # Only synthetic empty crates are visible to this call. No resolution,
    # external downloads, project scripts or repository Cargo configuration.
    with TemporaryDirectory() as work:
        directory = Path(work)
        (directory / "Cargo.toml").write_text(root_manifest)
        for file, body in MEMBERS.items():
            path = directory / file
            (path.parent / "src").mkdir(parents=True)
            (path.parent / "src/lib.rs").write_bytes(b"")
            path.write_text(body)
        (directory / "apps/README.md").write_text("regular files are ignored")
        (directory / "apps/docs").mkdir()
        (directory / "apps/docs/README.md").write_text("explicitly excluded directory")
        env = {key: os.environ[key] for key in ("PATH", "HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN",
                                                 "LD_LIBRARY_PATH") if key in os.environ}
        env.update(CARGO_HOME=str(directory / "cargo-home"), CARGO_NET_OFFLINE="true")
        result = subprocess.run(["cargo", "metadata", "--format-version", "1", "--no-deps", "--offline"],
                                cwd=work, env=env, check=True, timeout=30, capture_output=True)
        (directory / "Cargo.toml").write_text(without_tool(root_manifest))
        unbound = subprocess.run(result.args, cwd=work, env=env, timeout=30, capture_output=True)
        require(unbound.returncode != 0 and not unbound.stdout and b"tool" in unbound.stderr)
        (directory / "Cargo.toml").write_text(root_manifest)
        member = directory / "apps/b/Cargo.toml"
        member.write_text(duplicate_member())
        duplicate = subprocess.run(result.args, cwd=work, env=env, timeout=30, capture_output=True)
        require(duplicate.returncode != 0 and not duplicate.stdout and b"alpha" in duplicate.stderr)
        member.write_text(MEMBERS["apps/b/Cargo.toml"])
        spare = directory / "apps/spare"
        spare.mkdir()
        (spare / "README.md").write_text("tracked directory without a manifest")
        missing = subprocess.run(result.args, cwd=work, env=env, timeout=30, capture_output=True)
        require(missing.returncode != 0 and not missing.stdout and b"Cargo.toml" in missing.stderr)
        data = load(result.stdout)
        require(data["resolve"] is None and len(data["workspace_members"]) == 2)
        packages = {package["name"]: package for package in data["packages"]}
        require(set(packages) == {"alpha", "beta"})
        require(set(data["workspace_members"]) == {p["id"] for p in packages.values()})
        require(data["workspace_default_members"] == [packages["alpha"]["id"]])
        for name, edition, edges in (
            ("alpha", "2024", [("widget", None, "cfg(unix)")]),
            ("beta", "2021", [("widget", None, None), ("tool", "dev", 'cfg(target_arch = "wasm32")')]),
        ):
            item = packages[name]
            require(item["version"] == "1.0.0" and item["edition"] == edition)
            for dep in item["dependencies"]:
                require(dep["req"] == "^" + required and dep["source"] == REGISTRY)
                wanted = ["shared", "fast"] if name == "alpha" else (
                    ["test-hooks"] if dep["name"] == "tool" else ["shared"])
                require(sorted(dep["features"]) == sorted(wanted) and dep["optional"] == (name == "alpha"))
                edges.remove((dep["name"], dep["kind"], dep["target"]))
            require(not edges)


def path_members(binary):
    # All crates are synthetic. An unused workspace path is not itself an edge.
    files = {"Cargo.toml": """[workspace]
resolver = "3"
members = ["apps/cli"]
exclude = ["libs/excluded"]
[workspace.dependencies]
alias = { package = "engine", path = "libs/core" }
unused = { path = "libs/unused" }
"""}
    for directory, name, edges in [
        ("apps/cli", "cli", """[dependencies]
alias.workspace = true
[dev-dependencies]
excluded = { path = "../../libs/excluded" }
"""),
        ("libs/core", "engine", "[build-dependencies]\nhelper = { path = '../helper' }"),
        ("libs/helper", "helper", ""),
        ("libs/excluded", "excluded", ""),
        ("libs/unused", "unused", ""),
    ]:
        header = f'[package]\nname = "{name}"\nversion = "1.0.0"\nedition = "2021"\n'
        files[f"{directory}/Cargo.toml"] = header + edges
    with TemporaryDirectory() as work:
        root = Path(work)
        for file, body in files.items():
            path = root / file
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(body)
            if file != "Cargo.toml":
                (path.parent / "src").mkdir()
                (path.parent / "src/lib.rs").write_bytes(b"")
        env = {key: os.environ[key] for key in ("PATH", "HOME", "RUSTUP_HOME", "RUSTUP_TOOLCHAIN",
                                                 "LD_LIBRARY_PATH") if key in os.environ}
        env.update(CARGO_HOME=str(root / "cargo-home"), CARGO_NET_OFFLINE="true")
        metadata_result = subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--no-deps", "--offline"],
            cwd=work, env=env, check=True, timeout=30, capture_output=True)
        data = load(metadata_result.stdout)
        paths = sorted(Path(p["manifest_path"]).relative_to(root).as_posix()
                       for p in data["packages"] if p["id"] in data["workspace_members"])
        require(paths == ["apps/cli/Cargo.toml", "libs/core/Cargo.toml", "libs/helper/Cargo.toml"])
        snapshot = dict(files=files, config="{}", releases={})
        result = subprocess.run([binary, "plan"], cwd=work, env={}, check=True, timeout=30,
                                input=json.dumps(snapshot).encode(), capture_output=True)
        plan = load(result.stdout)
        owner, = plan["workspaces"]
        require(not result.stderr and not plan["warnings"] and owner["members"] == paths)
        count = default_members(binary, root, env, files, paths, metadata_result.args)
        return dict(path_members=len(paths), default_cases=count)


def default_members(binary, root, env, files, paths, command):
    # An empty list means Cargo accepted the selection but chose no packages.
    # None means the command failed because the default was not a member.
    for name in ("apps/README.md", "apps/docs/README.md"):
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text("documentation")
        files[name] = "documentation"
    base = files["Cargo.toml"]
    wildcard = base.replace('"apps/cli"', '"apps/*"').replace(
        '"libs/excluded"', '"libs/excluded", "apps/docs"')
    cases = [
        (base, [], []),
        (base, ["."], []),
        (base, ["apps/cli"], ["cli"]),
        (base, ["libs/core", "libs/helper"], ["engine", "helper"]),
        (base, ["libs/unused"], None),
        (base, ["libs/excluded"], None),
        (base, ["apps/missing"], None),
        (base, ["libs/*"], None),
        (base, ["apps/*"], None),
        (base, ["apps/c*"], ["cli"]),
        (base, ["apps/README.md"], []),
        (base, ["apps/R*"], []),
        (wildcard, ["apps/docs"], []),
        (wildcard, ["apps/*"], ["cli"]),
        (wildcard, ["apps/cli", "libs/core"], ["cli", "engine"]),
        (wildcard, ["libs/excluded"], None),
    ]
    for template, selectors, expected in cases:
        declaration = "default-members = " + json.dumps(selectors)
        manifest = template.replace("[workspace]\n", "[workspace]\n" + declaration + "\n", 1)
        files["Cargo.toml"] = manifest
        (root / "Cargo.toml").write_text(manifest)
        result = subprocess.run(command, cwd=root, env=env, timeout=30, capture_output=True)
        warnings = []
        if expected is None:
            require(result.returncode != 0 and b"default-members" in result.stderr)
            warnings.append("Cargo.toml: unresolved Cargo default member")
        else:
            require(result.returncode == 0)
            data = load(result.stdout)
            require(sorted(p["name"] for p in data["packages"]
                           if p["id"] in data["workspace_default_members"]) == expected)
            require(sorted(Path(p["manifest_path"]).relative_to(root).as_posix()
                           for p in data["packages"] if p["id"] in data["workspace_members"]) == paths)
        payload = dict(files=files, config="{}", releases={})
        check = subprocess.run([binary, "plan"], cwd=root, env={}, check=True, timeout=30,
                               input=json.dumps(payload).encode(), capture_output=True)
        plan = load(check.stdout)
        owner, = plan["workspaces"]
        require(not check.stderr and owner["members"] == paths and plan["warnings"] == warnings)
    return len(cases)


def workspace_digest(files):
    digest = hashlib.sha256(b"renovo-cargo-workspace-v1\0")
    for item in sorted(files.items()):
        for value in item:
            raw = value.encode("utf-8")
            digest.update(len(raw).to_bytes(8, "big"))
            digest.update(raw)
    return digest.hexdigest()


def reject_mixed_registry(binary, request, before):
    # Only beta uses tool. Moving its source must invalidate the entire
    # proposal, even when beta is outside the default selection and the
    # old and new tarball evidence is still valid.
    mixed = ROOT.replace('tool = "1.0.0"', 'tool = { version = "1.0.0", registry = "fixture-alt" }')
    lock, crates = resolve(mixed, MEMBERS, "1.0.0", REGISTRY, case="mixed")
    files = request["files"]
    require(crates == before and lock.count(ALTERNATE) == 1)
    require(lock.replace(ALTERNATE, REGISTRY) == files["Cargo.lock"])
    for manifest, source in [(mixed, lock), (ROOT, lock), (mixed, files["Cargo.lock"])]:
        changed = {**files, "Cargo.toml": manifest, "Cargo.lock": source}
        payload = json.dumps(dict(schema=1, files=changed)).encode()
        report = subprocess.run([binary, "verify-cargo-graph"], input=payload, env={},
                                capture_output=True, timeout=30)
        require(report.returncode == 1 and not report.stdout
                and report.stderr == b"renovo: invalid or unsupported Cargo graph\n")
        binding = workspace_digest(changed)
        trusted = [dict(row, workspace_sha256=binding) for row in request["trusted"]]
        check_proposal(binary, dict(request, files=changed, trusted=trusted), None)


def publish_workspace(binary, request, expected, object_format):
    check_proposal(binary, request, expected)
    disposable_branch(binary, request, expected, workspace=True, object_format=object_format)


def split_direct(binary, request, updated):
    members = MEMBERS.copy()
    members["apps/a/Cargo.toml"] += "[dependencies]\nsupport.workspace = true\n"
    declaration = 'support = "1.0.0"\n'
    manifest = ROOT + declaration
    lock, before = resolve(manifest, members, "1.0.0", REGISTRY, case="split")
    next_lock, after = resolve(updated + declaration, members, "1.0.1", REGISTRY, case="split")
    for version in ("1.0.0", "2.0.0"):
        name = "support " + version
        require(before[name] == after[name])
    for root, source in ((manifest, lock), (updated + declaration, next_lock)):
        files = {"Cargo.toml": root, "Cargo.lock": source, **members}
        report = subprocess.run([binary, "verify-cargo-graph"], env={}, capture_output=True,
                                input=json.dumps(dict(schema=1, files=files)).encode(), check=True, timeout=30)
        require(not report.stderr and load(report.stdout) == dict(
            schema=1, direct=3, target_specific=2, optional=1, development=1,
            transitive=1, edges=6, workspace_binding_required=True, workspace_sha256=workspace_digest(files)))
    files = {"Cargo.toml": manifest, "Cargo.lock": lock, **members}
    trusted = approvals(before, after, "1.0.1", workspace_digest(files), split=True)
    candidate = dict(request, files=files, trusted=trusted)
    publish_workspace(binary, candidate, {"Cargo.toml": updated + declaration, "Cargo.lock": next_lock}, "sha1")
    # Version-qualified outgoing references are ordered, approved evidence.
    for index in range(len(trusted)):
        changed = trusted.copy()
        changed[index] = dict(changed[index], resolved_dependencies=trusted[1 - index]["resolved_dependencies"])
        check_proposal(binary, dict(candidate, trusted=changed), None)
        changed[index] = dict(trusted[index], workspace_sha256=request["trusted"][index]["workspace_sha256"])
        check_proposal(binary, dict(candidate, trusted=changed), None)
    # A name-only receipt cannot authorize changing incoming references
    # to support 1.0.0, even with the right old checksum and output archive.
    previous = hashlib.sha256(before["support 1.0.0"]).hexdigest()
    receipt = approval(dict(name="support", checksum=previous), "1.0.1")
    receipt["workspace_sha256"] = workspace_digest(files)
    dep = dict(manager="cargo", datasource="crate", file="Cargo.toml", name="support", current="1.0.0")
    group = dict(name=request["group"]["name"], updates=[dict(dep=dep, next="1.0.1")])
    check_proposal(binary, dict(candidate, group=group, trusted=[receipt]), None)
    # Both versions stay independently reachable. Reachability alone would
    # miss a root edge incorrectly pointing to the other installed version.
    for ref in ("support", "support 2.0.0"):
        changed = lock.replace('"support 1.0.0"', json.dumps(ref), 1)
        require(changed != lock)
        payload = dict(schema=1, files={**files, "Cargo.lock": changed})
        report = subprocess.run([binary, "verify-cargo-graph"], env={}, capture_output=True,
                                input=json.dumps(payload).encode(), timeout=30)
        require(report.returncode == 1 and not report.stdout
                and report.stderr == b"renovo: invalid or unsupported Cargo graph\n")


def paired_targets(binary, request, updated, expected_lock):
    members = MEMBERS.copy()
    members["apps/b/Cargo.toml"] = members["apps/b/Cargo.toml"].replace(
        "[dependencies]", """[target.'cfg(unix)'.dependencies]
widget.workspace = true

[target.'cfg(windows)'.dependencies]""")
    lock, before = resolve(ROOT, members, "1.0.0", REGISTRY, case="paired")
    next_lock, after = resolve(updated, members, "1.0.1", REGISTRY, case="paired")
    require(lock == request["files"]["Cargo.lock"] and next_lock == expected_lock)
    files = {"Cargo.toml": ROOT, "Cargo.lock": lock, **members}
    binding = workspace_digest(files)
    report = subprocess.run([binary, "verify-cargo-graph"], env={}, capture_output=True,
                            input=json.dumps(dict(schema=1, files=files)).encode(), check=True, timeout=30)
    require(not report.stderr and load(report.stdout) == dict(
        schema=1, direct=2, target_specific=4, optional=1, development=1,
        transitive=1, edges=5, workspace_binding_required=True, workspace_sha256=binding))
    # Lock bytes alone cannot distinguish a normal declaration from the
    # two target declarations. A receipt for the unpaired member must fail.
    check_proposal(binary, dict(request, files=files), None)
    trusted = approvals(before, after, "1.0.1", binding)
    publish_workspace(binary, dict(request, files=files, trusted=trusted),
                      {"Cargo.toml": updated, "Cargo.lock": next_lock}, "sha256")


def shared_roles(binary, request, updated, expected_lock, role):
    require(role in ROLE_SETS)
    first, *remaining = ROLE_SETS[role]
    sections = {None: "[dependencies]", "dev": "[dev-dependencies]", "build": "[build-dependencies]"}
    members = MEMBERS.copy()
    path = "apps/b/Cargo.toml"
    members[path] = members[path].replace(sections[None], sections[first])
    for kind in remaining:
        members[path] += f"\n{sections[kind]}\nwidget.workspace = true\n"
    if role == "dev-features":
        # Move the only request for fast from alpha to the dev role in beta.
        alpha = "apps/a/Cargo.toml"
        members[alpha] = members[alpha].replace('features = ["fast"], ', "")
        members[path] += 'widget.features = ["fast"]\n'
    lock, before = resolve(ROOT, members, "1.0.0", REGISTRY, case=role)
    next_lock, after = resolve(updated, members, "1.0.1", REGISTRY, case=role)
    require(lock == request["files"]["Cargo.lock"] and next_lock == expected_lock)
    files = {"Cargo.toml": ROOT, "Cargo.lock": lock, **members}
    binding = workspace_digest(files)
    report = subprocess.run([binary, "verify-cargo-graph"], env={}, capture_output=True,
                            input=json.dumps(dict(schema=1, files=files)).encode(), check=True, timeout=30)
    require(not report.stderr and load(report.stdout) == dict(
        schema=1, direct=2, target_specific=2, optional=1, development=2 if "dev" in ROLE_SETS[role] else 1,
        transitive=1, edges=5, workspace_binding_required=True, workspace_sha256=binding))
    check_proposal(binary, dict(request, files=files), None)
    trusted = approvals(before, after, "1.0.1", binding)
    publish_workspace(binary, dict(request, files=files, trusted=trusted),
                      {"Cargo.toml": updated, "Cargo.lock": next_lock}, "sha1" if role == "build" else "sha256")
    invalid = 'widget.features = ["fast", "fast"]\n'
    for changed in [
        members[path].replace('widget.features = ["fast"]\n', "") + invalid,
        members[path] + "[target.'cfg(unix)'.dependencies]\nwidget.workspace = true\n",
    ]:
        altered = {**files, path: changed}
        rows = approvals(before, after, "1.0.1", workspace_digest(altered))
        check_proposal(binary, dict(request, files=altered, trusted=rows), None)


def disabled_defaults(binary, request, updated):
    def disable(source):
        return source.replace('features = ["shared"]', 'features = ["shared"], default-features = false')

    members = MEMBERS.copy()
    path = "apps/a/Cargo.toml"
    members[path] = members[path].replace("optional = true", "optional = true, default-features = false")
    manifest = disable(ROOT)
    lock, before = resolve(manifest, members, "1.0.0", REGISTRY, case="disabled")
    next_lock, after = resolve(disable(updated), members, "1.0.1", REGISTRY, case="disabled")
    files = {"Cargo.toml": manifest, "Cargo.lock": lock, **members}
    trusted = approvals(before, after, "1.0.1", workspace_digest(files))
    publish_workspace(binary, dict(request, files=files, trusted=trusted),
                      {"Cargo.toml": disable(updated), "Cargo.lock": next_lock}, "sha1")
    # A fresh binding cannot turn a conflicting override into a repetition.
    for changed in [
        {**files, "Cargo.toml": ROOT},
        {**files, "Cargo.toml": manifest.replace("default-features = false", "default-features = true")},
        {**files, path: members[path].replace("default-features = false", "default-features = true")},
    ]:
        rows = approvals(before, after, "1.0.1", workspace_digest(changed))
        check_proposal(binary, dict(request, files=changed, trusted=rows), None)


def renamed_dependency(binary, request, updated, expected_lock):
    def rename(source):
        return source.replace("widget = {", 'local_widget = { package = "widget",')

    members = {path: body.replace("widget = {", "local_widget = {") for path, body in MEMBERS.items()}
    manifest = rename(ROOT)
    lock, before = resolve(manifest, members, "1.0.0", REGISTRY, case="renamed")
    next_lock, after = resolve(rename(updated), members, "1.0.1", REGISTRY, case="renamed")
    require(lock == request["files"]["Cargo.lock"] and next_lock == expected_lock)
    files = {"Cargo.toml": manifest, "Cargo.lock": lock, **members}
    trusted = approvals(before, after, "1.0.1", workspace_digest(files))
    candidate = dict(request, files=files, trusted=trusted)
    publish_workspace(binary, candidate, {"Cargo.toml": rename(updated), "Cargo.lock": next_lock}, "sha256")
    check_proposal(binary, dict(candidate, trusted=request["trusted"]), None)
    incorrect = [dict(row, package="local_widget") if row["package"] == "widget" else row for row in trusted]
    check_proposal(binary, dict(candidate, trusted=incorrect), None)
    wrong = {**files, "apps/b/Cargo.toml": MEMBERS["apps/b/Cargo.toml"]}
    rebound = approvals(before, after, "1.0.1", workspace_digest(wrong))
    check_proposal(binary, dict(candidate, files=wrong, trusted=rebound), None)


def explicit_owner(binary, request, updated, expected_lock):
    member = "apps/b/Cargo.toml"

    def owner(path):
        return MEMBERS[member].replace("[package]", f'[package]\nworkspace = "{path}"')

    members = {**MEMBERS, member: owner("../..")}
    lock, before = resolve(ROOT, members, "1.0.0", REGISTRY, case="owner")
    next_lock, after = resolve(updated, members, "1.0.1", REGISTRY, case="owner")
    require(lock == request["files"]["Cargo.lock"] and next_lock == expected_lock)
    files = {**request["files"], member: members[member]}
    check_proposal(binary, dict(request, files=files), None)
    trusted = approvals(before, after, "1.0.1", workspace_digest(files))
    publish_workspace(binary, dict(request, files=files, trusted=trusted),
                      {"Cargo.toml": updated, "Cargo.lock": next_lock}, "sha256")
    # Do not submit redirected paths to Cargo. A fresh digest cannot
    # authorize a different parent or a noncanonical path to the owner.
    for path in ("..", "../../..", ".././.."):
        changed = {**files, member: owner(path)}
        rows = approvals(before, after, "1.0.1", workspace_digest(changed))
        check_proposal(binary, dict(request, files=changed, trusted=rows), None)
    return files


def package_only_default(binary, request, updated):
    # The sole default package contributes no edges. The second member
    # alone consumes both shared pins and requests the fast feature.
    alpha, beta = "apps/a/Cargo.toml", "apps/b/Cargo.toml"
    members = {alpha: MEMBERS[alpha].split("[target.", 1)[0],
               beta: MEMBERS[beta].replace("widget = { workspace = true }",
                                           'widget = { workspace = true, features = ["fast"] }')}
    lock, before = resolve(ROOT, members, "1.0.0", REGISTRY, case="package-only")
    next_lock, after = resolve(updated, members, "1.0.1", REGISTRY, case="package-only")
    files = {"Cargo.toml": ROOT, "Cargo.lock": lock, **members}
    binding = workspace_digest(files)
    report = subprocess.run([binary, "verify-cargo-graph"], env={}, capture_output=True,
                            input=json.dumps(dict(schema=1, files=files)).encode(), check=True, timeout=30)
    require(not report.stderr and load(report.stdout) == dict(
        schema=1, direct=2, target_specific=1, optional=0, development=1,
        transitive=1, edges=4, workspace_binding_required=True, workspace_sha256=binding))
    trusted = approvals(before, after, "1.0.1", binding)
    publish_workspace(binary, dict(request, files=files, trusted=trusted),
                      {"Cargo.toml": updated, "Cargo.lock": next_lock}, "sha1")
    # A valid approval cannot supply a missing member. The old lock also
    # contains an extra edge from alpha, despite identical registry pins.
    for changed in [{k: v for k, v in files.items() if k != alpha},
                    {**files, "Cargo.lock": request["files"]["Cargo.lock"]}]:
        rows = approvals(before, after, "1.0.1", workspace_digest(changed))
        check_proposal(binary, dict(request, files=changed, trusted=rows), None)
    return files


def replay(root, binary):
    metadata(ROOT, "1.0.0")
    targets = {"tool": "1.0.1", "widget": "1.0.1"}
    # Resolve the two fixed inputs independently of any patch supplied by
    # Renovo. No repository or external archive becomes a Cargo input.
    prefix, dependencies = ROOT.split("[workspace.dependencies]")
    updated = prefix + "[workspace.dependencies]" + dependencies.replace("1.0.0", "1.0.1")
    lock, before = resolve(ROOT, MEMBERS, "1.0.0", REGISTRY)
    expected_lock, after = resolve(updated, MEMBERS, "1.0.1", REGISTRY)
    require(before["support"] == after["support"])
    files = {"Cargo.toml": ROOT, "Cargo.lock": lock, **MEMBERS}
    binding = workspace_digest(files)
    trusted = approvals(before, after, "1.0.1", binding)
    snapshot = dict(files=files, config="{groupName:'shared'}",
                    releases={"crate:" + name: [version] for name, version in targets.items()})

    def run(args, payload):
        with TemporaryDirectory() as work:
            result = subprocess.run([binary, *args], cwd=work, env={}, check=True, timeout=30,
                                    input=json.dumps(payload).encode(), capture_output=True)
            require(not result.stderr)
            return load(result.stdout)

    report = run(["verify-cargo-graph"], {"schema": 1, "files": files})
    require(report == dict(schema=1, direct=2, target_specific=2, optional=1, development=1,
                           transitive=1, edges=5, workspace_binding_required=True,
                           workspace_sha256=binding))
    plan = run(["plan"], snapshot)
    require(not plan["warnings"] and plan["dependencies"] == 2)
    owner, = plan["workspaces"]
    require(owner["members"] == sorted(MEMBERS))
    duplicate = dict(snapshot, files={**files, "apps/b/Cargo.toml": duplicate_member()})
    with TemporaryDirectory() as work:
        rejected = subprocess.run([binary, "plan"], cwd=work, env={}, timeout=30,
                                  input=json.dumps(duplicate).encode(), capture_output=True)
        require(rejected.returncode == 1 and not rejected.stdout
                and rejected.stderr == b"renovo: invalid workspace graph\n")
    broken = {**files, "Cargo.toml": without_tool(ROOT)}
    unbound = run(["plan"], dict(snapshot, files=broken, releases={
        **snapshot["releases"], "crate:other": ["1.0.1"]
    }))
    require(unbound["warnings"] == ["apps/b/Cargo.toml: unresolved Cargo workspace inheritance"])
    owner, = unbound["workspaces"]
    require("incomplete_membership" in owner["shared_lock"]["blockers"])
    directories = {**files, "apps/README.md": "regular file", "apps/docs/README.md": "excluded"}
    require(not run(["plan"], dict(snapshot, files=directories))["warnings"])
    directories["apps/spare/README.md"] = "directory without a manifest"
    incomplete = run(["plan"], dict(snapshot, files=directories))
    require(incomplete["warnings"] == ["Cargo.toml: missing Cargo workspace member manifest"])
    workspace, = incomplete["workspaces"]
    require("incomplete_membership" in workspace["shared_lock"]["blockers"])
    group, = plan["groups"]
    job, = group["jobs"]
    require(job["manager"] == "cargo" and group["checked_files"] == ["Cargo.toml"])
    require(len(job["updates"]) == 2 and {u["dep"]["name"]: u["next"] for u in job["updates"]} == targets)
    base = "a" * 40
    request = dict(files=files, revision=base, trusted=trusted, group=dict(name="shared", updates=job["updates"]))
    reject_mixed_registry(binary, request, before)
    split_direct(binary, request, updated)
    paired_targets(binary, request, updated, expected_lock)
    for role in ROLE_SETS:
        shared_roles(binary, request, updated, expected_lock, role)
    disabled_defaults(binary, request, updated)
    renamed_dependency(binary, request, updated, expected_lock)
    for variant in (explicit_owner(binary, request, updated, expected_lock),
                    package_only_default(binary, request, updated)):
        confirmed = run(["plan"], dict(snapshot, files=variant))
        require(not confirmed["warnings"] and confirmed["workspaces"] == plan["workspaces"])
        require(confirmed["groups"] == plan["groups"])
    for index in range(len(trusted)):
        changed = trusted.copy()
        changed[index] = dict(changed[index], resolved_dependencies=[])
        check_proposal(binary, dict(request, trusted=changed), None)
    patch = run(["verify-cargo-update", "shared", base], request)
    require(set(patch) == {"Cargo.toml", "Cargo.lock"})
    manifest = patch["Cargo.toml"]
    require(reference(root, ROOT, targets) == manifest == updated)
    metadata(updated, "1.0.1")
    require(patch["Cargo.lock"] == expected_lock)
    disposable_branch(binary, request, patch, workspace=True)
    again = run(["plan"], dict(snapshot, files={**files, **patch}))
    require(not again["groups"] and not again["warnings"])
    return dict(revision=REVISION, members=2, inherited_edges=3, root_updates=2, changed_files=2,
                resolved_edges=5, generated_locks=25, rename_holds=3, disabled_default_holds=3,
                local_commits=12, idempotent_retries=12, stale_member_holds=12, owner_holds=4,
                package_only_holds=2, normal_build_holds=3, normal_dev_holds=3, dev_build_holds=3, all_role_holds=3,
                dev_feature_holds=3,
                split_direct_graphs=2, paired_targets=2, missing_edge_holds=2, mixed_registry_holds=3,
                **path_members(binary))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--binary", type=Path, default=Path("target/release/renovo"))
    args = parser.parse_args()
    try:
        print(json.dumps(replay(args.root, args.binary.resolve(strict=True)), sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError, tarfile.TarError):
        sys.exit("Workspace inheritance reference verification failed")


if __name__ == "__main__":
    main()
