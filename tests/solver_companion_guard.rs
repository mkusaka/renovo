//! Ordinary manifests and custom lock edits must not publish stale unmodeled artifacts.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const HOLD: &[u8] = b"renovo: solver companion artifact requires paired verification\n";
const DIRECT: &[u8] = b"renovo: lock artifact requires paired verification\n";
const LAYOUT: &[u8] = b"renovo: unsupported project layout\n";
const STAGE: &[u8] = b"renovo: remote state differs from approval\n";

fn write(root: &Path, path: &str, source: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, source).unwrap();
}

fn git(root: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

fn cli(root: &Path, args: &[&str], value: Option<&Value>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|value| ("LLVM_PROFILE_FILE", value)))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(value) = value {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(value).unwrap())
            .unwrap();
    } else {
        drop(child.stdin.take());
    }
    child.wait_with_output().unwrap()
}

fn ok(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn hold(output: Output, diagnostic: &[u8]) {
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stderr, diagnostic);
    assert!(output.stdout.is_empty());
}

fn init(root: &Path, object: &str) -> String {
    git(
        root,
        &[
            "init",
            "-q",
            "-b",
            "main",
            &format!("--object-format={object}"),
        ],
    );
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    git(root, &["rev-parse", "HEAD"])
}

fn stage_restore(root: &Path, base: &str, path: &str, replacement: &str, diagnostic: &[u8]) {
    write(root, path, replacement);
    git(root, &["add", path]);
    let tree = git(root, &["write-tree"]);
    let commit = git(
        root,
        &["commit-tree", &tree, "-p", base, "-m", "unreviewed fixture"],
    );
    let candidate = format!("refs/heads/renovo/{base}/{tree}");
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    git(root, &["update-ref", &candidate, &commit]);
    hold(
        cli(root, &["stage-check", base, &tree, &commit], None),
        STAGE,
    );
    assert!(
        cli(root, &["withdraw-local", base, &tree, &commit], None)
            .status
            .success()
    );
    hold(
        cli(root, &["restore-local", base, &tree, &commit], None),
        diagnostic,
    );
    assert_eq!(git(root, &["rev-parse", &recovery]), commit);
    assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
}

fn sample(path: &str, contents: &str, key: &str) -> Value {
    json!({"files":{(path):contents},"config":"{groupName:'weekly'}","releases":{(key):["1.4.5"]}})
}

const COMPOSER: &str = "{\"require\":{\"org/widget\":\"^1.2.3\"}}\n";
const PYTHON: &str = "[project]\ndependencies=['bar==1.2.3']\n";
const POETRY: &str = "[tool.poetry.dependencies]\nwidget='^1.2.3'\n";
const PIPENV: &str = "[packages]\nabc='==1.2.3'\n";
const PIXI: &str = "[dependencies]\nwidget='==1.2.3'\n";
const HELM: &str = "dependencies:\n- name: sample\n  version: 1.2.3\n";

#[test]
fn companion_locks_are_readable_but_prevent_stale_ordinary_writes_even_when_omitted() {
    for (object, path, source, release, marker) in [
        (
            "sha1",
            "composer.json",
            COMPOSER,
            "packagist:org/widget",
            "composer.lock",
        ),
        (
            "sha256",
            "python/pyproject.toml",
            PYTHON,
            "pypi:bar",
            "uv.lock",
        ),
        (
            "sha1",
            "py/member/pyproject.toml",
            PYTHON,
            "pypi:bar",
            "py/uv.lock",
        ),
        (
            "sha256",
            "poetry/pyproject.toml",
            POETRY,
            "pypi:widget",
            "poetry/poetry.lock",
        ),
        (
            "sha1",
            "poetry/pyproject.toml",
            POETRY,
            "pypi:widget",
            "poetry/pyproject.lock",
        ),
        (
            "sha256",
            "python/pyproject.toml",
            PYTHON,
            "pypi:bar",
            "python/pdm.lock",
        ),
        (
            "sha1",
            "python/pyproject.toml",
            PYTHON,
            "pypi:bar",
            "python/pixi.lock",
        ),
        ("sha256", "Pipfile", PIPENV, "pypi:abc", "Pipfile.lock"),
        ("sha1", "pixi.toml", PIXI, "conda:widget", "pixi.lock"),
        (
            "sha256",
            "charts/app/Chart.yaml",
            HELM,
            "helm:sample",
            "charts/app/Chart.lock",
        ),
        (
            "sha1",
            "legacy/requirements.yaml",
            HELM,
            "helm:sample",
            "legacy/requirements.lock",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, path, source);
        write(root, marker, "{}\n");
        let base = init(root, object);
        let omitted = sample(path, source, release);
        let mut complete = omitted.clone();
        complete["files"][marker] = "{}\n".into();
        let plan = ok(cli(root, &["plan"], Some(&complete)));
        assert_eq!(plan["groups"].as_array().unwrap().len(), 1, "{path}");
        hold(cli(root, &["patch", "weekly"], Some(&complete)), HOLD);
        hold(
            cli(root, &["branch", "weekly", &base], Some(&complete)),
            HOLD,
        );
        // Remove the marker from the working directory and the caller's
        // snapshot. It still exists in the independently committed base.
        fs::remove_file(root.join(marker)).unwrap();
        hold(
            cli(root, &["branch", "weekly", &base], Some(&omitted)),
            LAYOUT,
        );
        assert!(!git(root, &["show-ref"]).contains("refs/heads/renovo/"));
        stage_restore(root, &base, path, &source.replace("1.2.3", "1.4.5"), LAYOUT);
    }
}

#[test]
fn unrelated_or_descendant_locks_do_not_block_supported_independent_edits() {
    for (path, source, release, marker) in [
        (
            "apps/a/composer.json",
            COMPOSER,
            "packagist:org/widget",
            "apps/b/composer.lock",
        ),
        (
            "apps/a/pyproject.toml",
            PYTHON,
            "pypi:bar",
            "apps/a-old/uv.lock",
        ),
        (
            "apps/a/pyproject.toml",
            PYTHON,
            "pypi:bar",
            "apps/a/sub/uv.lock",
        ),
        (
            "apps/a/pyproject.toml",
            PYTHON,
            "pypi:bar",
            "apps/poetry.lock",
        ),
        ("apps/a/Pipfile", PIPENV, "pypi:abc", "apps/b/Pipfile.lock"),
        (
            "charts/a/Chart.yaml",
            HELM,
            "helm:sample",
            "charts/b/Chart.lock",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, path, source);
        write(root, marker, "{}\n");
        let base = init(root, "sha1");
        let mut input = sample(path, source, release);
        input["files"][marker] = "{}\n".into();
        assert!(
            cli(root, &["patch", "weekly"], Some(&input))
                .status
                .success(),
            "{path} {marker}"
        );
        let branch = ok(cli(root, &["branch", "weekly", &base], Some(&input)));
        let commit = branch["commit"].as_str().unwrap();
        let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
        assert!(
            cli(root, &["stage-check", &base, &tree, commit], None)
                .status
                .success()
        );
    }
}

fn custom(path: &str) -> Value {
    let config = json!({"customManagers":[{"customType":"regex",
        "managerFilePatterns":["/(?:composer\\.lock|pipfile\\.lock|poetry\\.lock|pyproject\\.lock|pdm\\.lock|uv\\.lock|pixi\\.lock|chart\\.lock|requirements\\.lock)[. ]*$/i"],
        "matchStrings":["version=(?<currentValue>[0-9.]+)"],"depNameTemplate":"fixture/alpha",
        "datasourceTemplate":"github-tags","versioningTemplate":"semver"}],
        "packageRules":[{"matchManagers":["custom.regex"],"groupName":"weekly"}]});
    json!({"files":{(path):"version=1.2.3\n"},"config":config.to_string(),"releases":{"github-tags:fixture/alpha":["1.4.5"]}})
}

#[test]
fn direct_custom_lock_edits_keep_extraction_but_not_ordinary_authority() {
    let paths = [
        "composer.lock",
        "Pipfile.lock",
        "poetry.lock",
        "nested/pyproject.lock",
        "nested/pdm.lock",
        "uv.lock",
        "pixi.lock",
        "chart/Chart.lock",
        "legacy/requirements.lock",
        "nested/case/pdm.LOCK",
    ];
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for path in paths {
        write(root, path, "version=1.2.3\n");
    }
    let base = init(root, "sha1");
    for path in paths {
        let input = custom(path);
        assert_eq!(
            ok(cli(root, &["extract"], Some(&input)))
                .as_array()
                .unwrap()
                .len(),
            1,
            "{path}"
        );
        hold(cli(root, &["plan"], Some(&input)), DIRECT);
        hold(cli(root, &["patch", "weekly"], Some(&input)), DIRECT);
        hold(
            cli(root, &["branch", "weekly", &base], Some(&input)),
            DIRECT,
        );
    }
    assert!(git(root, &["status", "--porcelain"]).is_empty());
    for path in ["nested/pdm.lock", "chart/Chart.lock", "composer.lock"] {
        stage_restore(root, &base, path, "version=1.4.5\n", DIRECT);
        // Disposable fixture only: restore its index/worktree for the next case.
        git(root, &["reset", "--hard", &base]);
    }
}

const REVIEWED_HOLD: &[u8] = b"renovo: Cargo or Bundler lock requires paired verification\n";
const CARGO: &str = "[dependencies]\nwidget = \"1.2.3\"\n";
const BUNDLE: &str = "gem 'rack', '~> 1.2.3'\n";

fn reviewed_sample(path: &str, source: &str, release: &str) -> Value {
    let mut value = sample(path, source, release);
    value["config"] =
        "{groupName:'weekly',packageRules:[{matchManagers:['bundler'],rangeStrategy:'bump'}]}"
            .into();
    value
}

#[test]
fn cargo_and_bundler_ordinary_writes_hold_the_actual_owner_without_disabling_plan() {
    for (object, path, source, release, marker) in [
        ("sha1", "Cargo.toml", CARGO, "crate:widget", "Cargo.lock"),
        (
            "sha256",
            "app/member/Cargo.toml",
            CARGO,
            "crate:widget",
            "Cargo.lock",
        ),
        (
            "sha1",
            "app/member/Cargo.toml",
            CARGO,
            "crate:widget",
            "app/Cargo.lock",
        ),
        ("sha256", "Gemfile", BUNDLE, "rubygems:rack", "Gemfile.lock"),
        (
            "sha1",
            "app/Gemfile",
            BUNDLE,
            "rubygems:rack",
            "Gemfile.lock",
        ),
        (
            "sha256",
            "app/Gemfile",
            BUNDLE,
            "rubygems:rack",
            "app/Gemfile.lock",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, path, source);
        write(root, marker, "# reviewed fixture lock\n");
        let base = init(root, object);
        let omitted = reviewed_sample(path, source, release);
        let mut complete = omitted.clone();
        complete["files"][marker] = "# reviewed fixture lock\n".into();
        let plan = ok(cli(root, &["plan"], Some(&complete)));
        assert_eq!(plan["groups"].as_array().unwrap().len(), 1);
        hold(
            cli(root, &["patch", "weekly"], Some(&complete)),
            REVIEWED_HOLD,
        );
        hold(
            cli(root, &["branch", "weekly", &base], Some(&complete)),
            REVIEWED_HOLD,
        );
        // Git checks the actual committed owner, even when the independent
        // caller and current worktree omit the old lock.
        fs::remove_file(root.join(marker)).unwrap();
        hold(
            cli(root, &["branch", "weekly", &base], Some(&omitted)),
            REVIEWED_HOLD,
        );
        stage_restore(
            root,
            &base,
            path,
            &source.replace("1.2.3", "1.4.5"),
            REVIEWED_HOLD,
        );
    }
}

#[test]
fn unrelated_cargo_locks_and_non_root_bundler_ancestors_do_not_block_independent_edits() {
    for (path, source, release, marker) in [
        (
            "a/member/Cargo.toml",
            CARGO,
            "crate:widget",
            "a/member-old/Cargo.lock",
        ),
        (
            "a/member/Cargo.toml",
            CARGO,
            "crate:widget",
            "a/member/sub/Cargo.lock",
        ),
        (
            "ruby/app/Gemfile",
            BUNDLE,
            "rubygems:rack",
            "ruby/Gemfile.lock",
        ),
        (
            "ruby/app/Gemfile",
            BUNDLE,
            "rubygems:rack",
            "ruby/app-old/Gemfile.lock",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, path, source);
        write(root, marker, "# unrelated fixture lock\n");
        let base = init(root, "sha1");
        let mut input = reviewed_sample(path, source, release);
        input["files"][marker] = "# unrelated fixture lock\n".into();
        assert!(
            cli(root, &["patch", "weekly"], Some(&input))
                .status
                .success()
        );
        let branch = ok(cli(root, &["branch", "weekly", &base], Some(&input)));
        let commit = branch["commit"].as_str().unwrap();
        let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
        assert!(
            cli(root, &["stage-check", &base, &tree, commit], None)
                .status
                .success()
        );
    }
}

fn cargo_lock(version: &str, checksum: &str) -> String {
    format!(
        r#"version = 4

[[package]]
name = "demo"
version = "{version}"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "{checksum}"

[[package]]
name = "probe"
version = "0.1.0"
dependencies = [
 "demo",
]
"#
    )
}

fn bundle_lock(version: &str, checksum: &str) -> String {
    format!(
        "GEM\n  remote: https://rubygems.org/\n  specs:\n    demo ({version})\n    extra (2.0.0)\n\nPLATFORMS\n  ruby\n\nDEPENDENCIES\n  demo (= {version})\n  extra (= 2.0.0)\n\nCHECKSUMS\n  demo ({version}) sha256={checksum}\n  extra (2.0.0) sha256={}\n\nBUNDLED WITH\n   2.6.1\n",
        "c".repeat(64)
    )
}

#[test]
fn independently_reviewed_sibling_cargo_and_bundler_pairs_keep_local_and_stage_contract() {
    let cargo_manifest = "[package]\nname = \"probe\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[dependencies]\ndemo = \"1.0.0\"\n";
    let bundle_manifest =
        "source 'https://rubygems.org'\n\ngem 'demo', '1.0.0'\ngem \"extra\", \"2.0.0\"\n";
    let old_checksum = "a".repeat(64);
    let new_checksum = "b".repeat(64);
    for (manager, manifest, source, root_lock, sibling, old, new, releases) in [
        (
            "cargo",
            "app/Cargo.toml",
            cargo_manifest,
            "Cargo.lock",
            "app/Cargo.lock",
            cargo_lock("1.0.0", &old_checksum),
            cargo_lock("1.1.0", &new_checksum),
            json!({"crate:demo":["1.1.0"]}),
        ),
        (
            "bundler",
            "app/Gemfile",
            bundle_manifest,
            "Gemfile.lock",
            "app/Gemfile.lock",
            bundle_lock("1.0.0", &old_checksum),
            bundle_lock("1.1.0", &new_checksum),
            json!({"rubygems:demo":["1.1.0"],"rubygems:extra":["2.0.0"]}),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, manifest, source);
        write(root, sibling, &old);
        // Nearest sibling wins over an actual other ancestor/fallback lock.
        write(root, root_lock, "# separate ancestor fixture\n");
        let base = init(root, "sha1");
        let input = json!({"snapshot":{"revision":base,"config":"{groupName:'weekly'}","files":{(manifest):source,(sibling):old},"releases":releases},
             "candidates":{(sibling):new},"trusted":[{"manager":manager,"file":manifest,"package":"demo","version":"1.1.0","checksum":new_checksum}]});
        let branch = ok(cli(root, &["branch-locked", "weekly", &base], Some(&input)));
        let commit = branch["commit"].as_str().unwrap();
        let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
        assert_eq!(
            git(root, &["show", &format!("{commit}:{manifest}")]),
            source.replace("1.0.0", "1.1.0").trim()
        );
        assert_eq!(
            git(root, &["show", &format!("{commit}:{sibling}")]),
            new.trim()
        );
        assert_eq!(
            git(root, &["show", &format!("{commit}:{root_lock}")]),
            "# separate ancestor fixture"
        );
        assert!(
            cli(root, &["stage-check", &base, &tree, commit], None)
                .status
                .success()
        );
        assert!(
            cli(root, &["withdraw-local", &base, &tree, commit], None)
                .status
                .success()
        );
        assert!(
            cli(root, &["restore-local", &base, &tree, commit], None)
                .status
                .success()
        );
        assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
    }
}

#[test]
fn changing_a_non_owner_ancestor_lock_cannot_substitute_for_the_nearest_cargo_pair() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "app/Cargo.toml", CARGO);
    write(root, "app/Cargo.lock", "# nearest owner\n");
    write(root, "Cargo.lock", "# unrelated ancestor\n");
    let base = init(root, "sha1");
    // Construct only a disposable stale Git candidate with a root lock
    // edit and the member manifest edit, intentionally omitting its owner.
    write(root, "Cargo.lock", "# wrong changed lock\n");
    git(root, &["add", "Cargo.lock"]);
    stage_restore(
        root,
        &base,
        "app/Cargo.toml",
        &CARGO.replace("1.2.3", "1.4.5"),
        REVIEWED_HOLD,
    );
}

const BAZEL: &str = "bazel_dep(name = \"widget\", version = \"1.2.3\")\n";
const CONAN: &str = "[requires]\nwidget/1.2.3\n";
const SWIFT: &str = "    .package(url: \"https://github.com/org/widget.git\", from: \"1.2.3\"),\n";
const DEVBOX: &str = "{\"packages\":[\"widget@1.2.3\"]}\n";
const SWIFT_RESOLVED: &str = "{\"pins\":[{\"identity\":\"widget\",\"kind\":\"remoteSourceControl\",\"location\":\"https://github.com/org/widget.git\",\"state\":{\"revision\":\"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\",\"version\":\"1.2.3\"}}],\"version\":2}\n";

fn extended_custom(path: &str, source: &str, expression: &str) -> Value {
    let policy = json!({"customManagers":[{"customType":"regex","managerFilePatterns":[path],
        "matchStrings":[expression],"depNameTemplate":"fixture/alpha","datasourceTemplate":"github-tags",
        "versioningTemplate":"semver"}],"packageRules":[{"matchManagers":["custom.regex"],"groupName":"weekly"}]});
    json!({"files":{(path):source},"config":policy.to_string(),"releases":{"github-tags:fixture/alpha":["1.4.5"]}})
}

#[test]
fn bazel_conan_devbox_and_repository_wide_swift_lock_ownership_hold_stale_writes() {
    let bazel_custom = "bazel_dep(name = \"widget\", version=\"1.2.3\")\n";
    let conan_python = "requires = \"widget/1.2.3\"\n";
    for (object, path, source, marker, marker_source, input) in [
        (
            "sha1",
            "app/MODULE.bazel",
            BAZEL,
            "app/MODULE.bazel.lock",
            "{}\n",
            sample("app/MODULE.bazel", BAZEL, "bazel:widget"),
        ),
        (
            "sha256",
            "app/part.MODULE.bazel",
            bazel_custom,
            "app/MODULE.bazel.lock",
            "{}\n",
            extended_custom(
                "app/part.MODULE.bazel",
                bazel_custom,
                "version=\"(?<currentValue>[0-9.]+)\"",
            ),
        ),
        (
            "sha1",
            "app/conanfile.txt",
            CONAN,
            "app/conan.lock",
            "{}\n",
            sample("app/conanfile.txt", CONAN, "conan:widget"),
        ),
        (
            "sha256",
            "app/member/conanfile.txt",
            CONAN,
            "app/conan.lock",
            "{}\n",
            sample("app/member/conanfile.txt", CONAN, "conan:widget"),
        ),
        (
            "sha1",
            "app/member/conanfile.py",
            conan_python,
            "conan.lock",
            "{}\n",
            extended_custom(
                "app/member/conanfile.py",
                conan_python,
                "widget/(?<currentValue>[0-9.]+)",
            ),
        ),
        (
            "sha256",
            "app/Package.swift",
            SWIFT,
            "app/Package.resolved",
            SWIFT_RESOLVED,
            sample("app/Package.swift", SWIFT, "github-tags:org/widget"),
        ),
        (
            "sha1",
            "app/Package.swift",
            SWIFT,
            "Other.xcodeproj/project.xcworkspace/xcshareddata/swiftpm/Package.resolved",
            SWIFT_RESOLVED,
            sample("app/Package.swift", SWIFT, "github-tags:org/widget"),
        ),
        (
            "sha256",
            "app/devbox.json",
            DEVBOX,
            "app/devbox.lock",
            "{}\n",
            sample("app/devbox.json", DEVBOX, "devbox:widget"),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, path, source);
        write(root, marker, marker_source);
        let base = init(root, object);
        let mut complete = input.clone();
        complete["files"][marker] = marker_source.into();
        let plan = ok(cli(root, &["plan"], Some(&complete)));
        assert_eq!(plan["groups"].as_array().unwrap().len(), 1, "{path}");
        hold(cli(root, &["patch", "weekly"], Some(&complete)), HOLD);
        hold(
            cli(root, &["branch", "weekly", &base], Some(&complete)),
            HOLD,
        );
        fs::remove_file(root.join(marker)).unwrap();
        hold(
            cli(root, &["branch", "weekly", &base], Some(&input)),
            LAYOUT,
        );
        stage_restore(root, &base, path, &source.replace("1.2.3", "1.4.5"), LAYOUT);
    }
}

#[test]
fn extended_ownership_leaves_unrelated_directories_and_non_manifest_names_unchanged() {
    let backup = "version=1.2.3\n";
    for (path, source, marker, marker_source, input) in [
        (
            "a/MODULE.bazel",
            BAZEL,
            "b/MODULE.bazel.lock",
            "{}\n",
            sample("a/MODULE.bazel", BAZEL, "bazel:widget"),
        ),
        (
            "a/member/conanfile.txt",
            CONAN,
            "a/member-old/conan.lock",
            "{}\n",
            sample("a/member/conanfile.txt", CONAN, "conan:widget"),
        ),
        (
            "a/member/conanfile.txt",
            CONAN,
            "a/member/child/conan.lock",
            "{}\n",
            sample("a/member/conanfile.txt", CONAN, "conan:widget"),
        ),
        (
            "a/devbox.json",
            DEVBOX,
            "b/devbox.lock",
            "{}\n",
            sample("a/devbox.json", DEVBOX, "devbox:widget"),
        ),
        (
            "swift/Package.swift",
            SWIFT,
            "swift/Package.resolved.bak",
            SWIFT_RESOLVED,
            sample("swift/Package.swift", SWIFT, "github-tags:org/widget"),
        ),
        (
            "swift/Package.swift.backup",
            backup,
            "another/Package.resolved",
            SWIFT_RESOLVED,
            extended_custom(
                "swift/Package.swift.backup",
                backup,
                "version=(?<currentValue>[0-9.]+)",
            ),
        ),
        (
            "composer.json",
            COMPOSER,
            "another/Package.resolved",
            SWIFT_RESOLVED,
            sample("composer.json", COMPOSER, "packagist:org/widget"),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, path, source);
        write(root, marker, marker_source);
        let base = init(root, "sha1");
        let mut complete = input;
        complete["files"][marker] = marker_source.into();
        assert!(
            cli(root, &["patch", "weekly"], Some(&complete))
                .status
                .success(),
            "{path} {marker}"
        );
        let branch = ok(cli(root, &["branch", "weekly", &base], Some(&complete)));
        let commit = branch["commit"].as_str().unwrap();
        let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
        assert!(
            cli(root, &["stage-check", &base, &tree, commit], None)
                .status
                .success()
        );
    }
}

#[test]
fn extended_artifact_names_are_not_ordinary_custom_manifest_updates() {
    let paths = [
        "MODULE.bazel.lock",
        "nested/conan.lock",
        "x/Package.resolved",
        "x/OtherPackage.resolved",
        "devbox.lock",
        "mix.lock",
        "nested/rebar.lock",
        "Manifest.toml",
        "nested/JuliaManifest-v1.12.toml",
        "cabal.project.freeze",
        "nested/stack.yaml.lock",
    ];
    let source = "version=1.2.3\n";
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for path in paths {
        write(root, path, source);
    }
    let base = init(root, "sha1");
    for path in paths {
        let input = extended_custom(path, source, "version=(?<currentValue>[0-9.]+)");
        assert_eq!(
            ok(cli(root, &["extract"], Some(&input)))
                .as_array()
                .unwrap()
                .len(),
            1
        );
        hold(cli(root, &["plan"], Some(&input)), DIRECT);
        hold(cli(root, &["patch", "weekly"], Some(&input)), DIRECT);
        hold(
            cli(root, &["branch", "weekly", &base], Some(&input)),
            DIRECT,
        );
        stage_restore(root, &base, path, "version=1.4.5\n", DIRECT);
        // All modifications are in this disposable synthetic repository.
        git(root, &["reset", "--hard", &base]);
    }
}

const BAZEL_REGISTRY_HOLD: &[u8] = b"renovo: Bazel registry metadata requires explicit review\n";

#[test]
fn ordinary_bazel_write_holds_unmodeled_sibling_registry_context_even_if_hidden() {
    let alternate = "bazel_dep(name = \"widget\", version=\"1.2.3\")\n";
    for (object, path, source, marker, marker_source, input) in [
        (
            "sha1",
            "app/MODULE.bazel",
            BAZEL,
            "app/.bazelrc",
            "common --registry=https://example.invalid/registry\n",
            sample("app/MODULE.bazel", BAZEL, "bazel:widget"),
        ),
        (
            "sha256",
            "app/MODULE.bazel",
            BAZEL,
            "app/.BAZELRC",
            "build --jobs=4\n",
            sample("app/MODULE.bazel", BAZEL, "bazel:widget"),
        ),
        (
            "sha1",
            "app/part.MODULE.bazel",
            alternate,
            "app/.bazelrc",
            "try-import %workspace%/registry.bazelrc\n",
            extended_custom(
                "app/part.MODULE.bazel",
                alternate,
                "version=\"(?<currentValue>[0-9.]+)\"",
            ),
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, path, source);
        write(root, marker, marker_source);
        let base = init(root, object);
        let mut complete = input.clone();
        complete["files"][marker] = marker_source.into();
        assert_eq!(
            ok(cli(root, &["plan"], Some(&complete)))["groups"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        hold(
            cli(root, &["patch", "weekly"], Some(&complete)),
            BAZEL_REGISTRY_HOLD,
        );
        hold(
            cli(root, &["branch", "weekly", &base], Some(&complete)),
            BAZEL_REGISTRY_HOLD,
        );
        fs::remove_file(root.join(marker)).unwrap();
        hold(
            cli(root, &["branch", "weekly", &base], Some(&input)),
            LAYOUT,
        );
        stage_restore(root, &base, path, &source.replace("1.2.3", "1.4.5"), LAYOUT);
    }
}

#[test]
fn unrelated_bazelrc_and_direct_config_intent_are_not_lock_artifacts() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "app/MODULE.bazel", BAZEL);
    write(root, "other/.bazelrc", "version=1.2.3\n");
    let base = init(root, "sha1");
    let mut input = sample("app/MODULE.bazel", BAZEL, "bazel:widget");
    input["files"]["other/.bazelrc"] = "version=1.2.3\n".into();
    assert!(
        cli(root, &["patch", "weekly"], Some(&input))
            .status
            .success()
    );
    let branch = ok(cli(root, &["branch", "weekly", &base], Some(&input)));
    let commit = branch["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    assert!(
        cli(root, &["stage-check", &base, &tree, commit], None)
            .status
            .success()
    );
    // A direct custom metadata edit remains an explicit config edit, not
    // a solver artifact write, even when it belongs to a tracked workspace.
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "app/MODULE.bazel", BAZEL);
    write(root, "app/.bazelrc", "version=1.2.3\n");
    let base = init(root, "sha1");
    let direct = extended_custom(
        "app/.bazelrc",
        "version=1.2.3\n",
        "version=(?<currentValue>[0-9.]+)",
    );
    assert!(
        cli(root, &["patch", "weekly"], Some(&direct))
            .status
            .success()
    );
    let branch = ok(cli(root, &["branch", "weekly", &base], Some(&direct)));
    let commit = branch["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    assert!(
        cli(root, &["stage-check", &base, &tree, commit], None)
            .status
            .success()
    );
}

#[test]
fn elm_published_graph_is_not_an_unreviewed_manifest_edit() {
    const APP: &str = r#"{"type":"application","elm-version":"0.19.1","dependencies":{"direct":{"org/widget":"1.2.3"},"indirect":{"org/transitive":"1.2.3"}},"test-dependencies":{"direct":{"org/test":"1.2.3"},"indirect":{"org/helper":"1.2.3"}}}"#;
    const EMPTY: &str = r#"{"type":"application","elm-version":"0.19.1"}"#;
    const GRAPH: &[u8] = b"renovo: Elm application requires reviewed published dependency graph\n";
    for format in ["sha1", "sha256"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, "app/elm.json", APP);
        let base = init(root, format);
        let mut req = json!({"files":{"app/elm.json":APP}, "config":"{\"versioning\":\"elm\"}","releases":{"github-tags:elm/compiler":["0.19.1"],"elm-package:org/widget":["1.2.3","1.3.0"],"elm-package:org/transitive":["1.2.3"],"elm-package:org/test":["1.2.3"],"elm-package:org/helper":["1.2.3"]}});
        let report = ok(cli(root, &["plan-evidence"], Some(&req)));
        assert_eq!(report["dependencies"], 5);
        let group = report["groups"][0]["name"].as_str().unwrap();
        hold(cli(root, &["patch", group], Some(&req)), GRAPH);
        hold(cli(root, &["branch", group, &base], Some(&req)), GRAPH);
        // A fabricated empty application cannot hide committed package owners.
        req["files"]["app/elm.json"] = EMPTY.into();
        req["releases"] = json!({"github-tags:elm/compiler":["0.19.1","0.20.0"]});
        let empty_plan = ok(cli(root, &["plan-evidence"], Some(&req)));
        let compiler = empty_plan["groups"][0]["name"].as_str().unwrap();
        assert!(cli(root, &["patch", compiler], Some(&req)).status.success());
        assert!(
            !cli(root, &["branch", compiler, &base], Some(&req))
                .status
                .success()
        );
        stage_restore(
            root,
            &base,
            "app/elm.json",
            &APP.replace("1.2.3", "1.3.0"),
            GRAPH,
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "elm.json", EMPTY);
    let base = init(root, "sha1");
    // Even an empty original must not authorize an unreviewed nonempty
    // candidate reconstructed by an unrelated custom source.
    stage_restore(root, &base, "elm.json", APP, GRAPH);
}

#[test]
fn unity_editor_generic_candidate_staging_and_restore_cannot_claim_pair_authority() {
    const SOURCE: &str =
        "m_EditorVersion: 2022.3.11f1\nm_EditorVersionWithRevision: 2022.3.11f1 (abcdef123456)\n";
    const HOLD: &[u8] = b"renovo: Unity editor requires reviewed version and revision pair\n";
    for format in ["sha1", "sha256"] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = "game/ProjectSettings/ProjectVersion.txt";
        write(root, path, SOURCE);
        let base = init(root, format);
        let observed = ok(cli(
            root,
            &["extract"],
            Some(&json!({"files":{(path):SOURCE},"config":"{}","releases":{}})),
        ));
        assert_eq!(observed.as_array().unwrap().len(), 2);
        let next = SOURCE
            .replace("2022.3.11f1", "2022.3.12f1")
            .replace("abcdef123456", "abcdee123456");
        stage_restore(root, &base, path, &next, HOLD);
    }
}

const MIX_HEX: &str = "defmodule Sample.MixProject do\n  defp deps do\n    [\n      {:widget, \"1.2.3\"}\n    ]\n  end\nend\n";
const REBAR_HEX: &str = "{deps, [\n  {widget, \"1.2.3\"}\n]}.\n";

#[test]
fn hex_ancestor_and_hidden_lock_ownership_holds_ordinary_writes() {
    for (object, path, source, marker) in [
        ("sha1", "apps/a/mix.exs", MIX_HEX, "mix.lock"),
        ("sha256", "apps/a/mix.exs", MIX_HEX, "apps/mix.lock"),
        (
            "sha1",
            "apps/a/rebar.config",
            REBAR_HEX,
            "apps/a/rebar.lock",
        ),
        ("sha256", "apps/a/rebar.config", REBAR_HEX, "rebar.lock"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, path, source);
        write(root, marker, "{}\n");
        let base = init(root, object);
        let omitted = sample(path, source, "hex:widget");
        let mut complete = omitted.clone();
        complete["files"][marker] = json!("{}\n");
        assert_eq!(
            ok(cli(root, &["plan"], Some(&complete)))["groups"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        hold(cli(root, &["patch", "weekly"], Some(&complete)), HOLD);
        hold(
            cli(root, &["branch", "weekly", &base], Some(&complete)),
            HOLD,
        );
        fs::remove_file(root.join(marker)).unwrap();
        hold(
            cli(root, &["branch", "weekly", &base], Some(&omitted)),
            LAYOUT,
        );
        stage_restore(root, &base, path, &source.replace("1.2.3", "1.4.5"), LAYOUT);
    }
    for (path, source, unrelated) in [
        ("apps/a/mix.exs", MIX_HEX, "apps/a-other/mix.lock"),
        ("apps/a/rebar.config", REBAR_HEX, "apps/a/child/rebar.lock"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut input = sample(path, source, "hex:widget");
        input["files"][unrelated] = json!("{}\n");
        let output = ok(cli(root, &["patch", "weekly"], Some(&input)));
        assert_eq!(output[path], source.replace("1.2.3", "1.4.5"));
    }
}

const JULIA: &str =
    "[deps]\nWidget=\"00000000-0000-4000-8000-000000000001\"\n[compat]\nWidget=\"=1.2.3\"\n";
#[test]
fn julia_default_lock_and_workspace_ancestor_hold_hidden_ordinary_operations() {
    for (object, path, marker, contents) in [
        ("sha1", "Project.toml", "Manifest.toml", "# inert fixture\n"),
        (
            "sha256",
            "app/JuliaProject.toml",
            "app/JuliaManifest-v1.12.toml",
            "# inert fixture\n",
        ),
        (
            "sha1",
            "app/Project.toml",
            "Manifest-v1.11.toml",
            "# inert fixture\n",
        ),
        (
            "sha256",
            "app/Project.toml",
            "JuliaProject.toml",
            "[workspace]\nprojects=[\"app\"]\n",
        ),
        (
            "sha1",
            "Project.toml",
            "JuliaProject.toml",
            "[compat]\njulia=\"1.12\"\n",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, path, JULIA);
        write(root, marker, contents);
        let base = init(root, object);
        let omitted = sample(path, JULIA, "julia-general-metadata:Widget");
        let mut complete = omitted.clone();
        complete["files"][marker] = contents.into();
        assert_eq!(
            ok(cli(root, &["plan"], Some(&complete)))["groups"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        hold(cli(root, &["patch", "weekly"], Some(&complete)), HOLD);
        hold(
            cli(root, &["branch", "weekly", &base], Some(&complete)),
            HOLD,
        );
        hold(
            cli(root, &["branch", "weekly", &base], Some(&omitted)),
            LAYOUT,
        );
        stage_restore(root, &base, path, &JULIA.replace("1.2.3", "1.4.5"), LAYOUT);
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let path = "app/Project.toml";
    let marker = "app-other/Manifest-v1.12.toml";
    write(root, path, JULIA);
    write(root, marker, "# unrelated\n");
    let base = init(root, "sha1");
    let mut request = sample(path, JULIA, "julia-general-metadata:Widget");
    request["files"][marker] = "# unrelated\n".into();
    assert!(
        cli(root, &["patch", "weekly"], Some(&request))
            .status
            .success()
    );
    assert!(
        cli(root, &["branch", "weekly", &base], Some(&request))
            .status
            .success()
    );
}

#[test]
fn cabal_known_project_or_freeze_owner_blocks_ordinary_hidden_edits() {
    let file = "app/sample.cabal";
    let source = "library\n  build-depends: widget ==1.2.3\n";
    for marker in [
        "cabal.project.freeze",
        "app/stack.yaml.lock",
        "cabal.project",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        write(root, file, source);
        write(root, marker, "# inert\n");
        let base = init(root, "sha1");
        let omitted = sample(file, source, "hackage:widget");
        let mut complete = omitted.clone();
        complete["files"][marker] = "# inert\n".into();
        assert_eq!(
            ok(cli(root, &["plan"], Some(&complete)))["groups"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        hold(cli(root, &["patch", "weekly"], Some(&complete)), HOLD);
        hold(
            cli(root, &["branch", "weekly", &base], Some(&omitted)),
            LAYOUT,
        );
        stage_restore(root, &base, file, &source.replace("1.2.3", "1.4.5"), LAYOUT);
    }
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut input = sample(file, source, "hackage:widget");
    input["files"]["app-other/cabal.project.freeze"] = "# unrelated\n".into();
    assert!(
        cli(root, &["patch", "weekly"], Some(&input))
            .status
            .success()
    );
}
