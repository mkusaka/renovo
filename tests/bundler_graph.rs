//! Inert single-platform Bundler graph evidence. No gems are downloaded.
use renovo::lockfile::bundler::graph::verify;
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

const MANIFEST: &str = r#"source 'https://rubygems.org'
ruby "3.2.1"
# gem 'not-installed'
gem 'app', '~> 1.2', require: false
group :development, :test do
  gem 'dev', '>= 3.1.0', '< 4'
end
gem 'test', platforms: [:mri, :mingw, :x64_mingw]
gem 'extra', platforms: [:mingw, :mswin, :x64_mingw, :jruby]
"#;
const LOCK: &str = "GEM
  remote: https://rubygems.org/
  specs:
    app (1.9.2)
      helper (~> 0.8.0, >= 0.8.3)
      bundler (>= 2.1)
    helper (0.8.3-x86_64-linux)
    dev (3.1.0)
      helper (> 0.7, < 1)
    test (0.1.0)
      dev (= 3.1.0)

PLATFORMS
  x86_64-linux

DEPENDENCIES
  app (~> 1.2)
  dev (>= 3.1.0, < 4)
  test
  extra

RUBY VERSION
   ruby 3.2.1p70

BUNDLED WITH
   2.2.16
";

fn run(body: Value) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg("verify-bundler-graph")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(body.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn inspected_counts_are_the_only_output() {
    let output = run(json!({"schema":1,"manifest":MANIFEST,"lock":LOCK}));
    assert!(output.status.success() && output.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        json!({"schema":1,"direct":4,"unversioned":2,"platform_without_spec":1,"specs":4,"edges":4})
    );
    for input in [
        json!({"schema":2,"manifest":MANIFEST,"lock":LOCK}),
        json!({"schema":1,"manifest":MANIFEST,"lock":LOCK,"trusted":["REDACTED_SAMPLE"]}),
        json!({"schema":1,"manifest":MANIFEST,"lock":LOCK.replace("app (1.9.2)","app (REDACTED_SAMPLE)")}),
    ] {
        let rejected = run(input);
        assert!(!rejected.status.success() && rejected.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&rejected.stderr).contains("REDACTED_SAMPLE"));
    }
}

#[test]
fn no_dynamic_gemfile_or_unreviewed_source() {
    for (old, new) in [
        ("rubygems.org", "example.invalid"),
        ("ruby \"3.2.1\"", "ruby \"3.1.0\""),
        ("gem 'app'", "gem variable"),
        ("require: false", "git: 'example.invalid'"),
        ("< 4", "< 5"),
        ("group :development, :test do", "if flag"),
        ("end\n", ""),
        ("gem 'test',", "gem 'test'\ngem 'test',"),
        ("gem 'extra', platforms:", "gem 'extra', groups:"),
        ("# gem 'not-installed'", "eval_gemfile 'other'"),
        ("# gem 'not-installed'", "gem 'missed'"),
    ] {
        assert!(verify(&MANIFEST.replace(old, new), LOCK).is_err(), "{old}");
    }
}

#[test]
fn every_selected_version_and_edge_is_checked() {
    for (old, new) in [
        ("rubygems.org", "example.invalid"),
        ("app (1.9.2)", "app (2.0.0)"),
        ("app (1.9.2)", "app (1.9.2)\n    app (1.9.2)"),
        ("dev (3.1.0)", "dev (4.0.0)"),
        ("helper (0.8.3-", "helper (0.8.2-"),
        ("helper (0.8.3-", "helper (0.9.0-"),
        ("helper (0.8.3-", "helper (0.8.3-beta-"),
        ("helper (0.8.3-x86_64-linux)", "helper (0.8.3-arm64-linux)"),
        ("      helper (> 0.7, < 1)", "      missing"),
        ("      helper (> 0.7, < 1)", "      helper\n      helper"),
        (
            "      helper (> 0.7, < 1)",
            "      helper (>= 0.7, < 1, = 0.8.3)",
        ),
        ("dev (= 3.1.0)", "dev (= 3.1.1)"),
        ("      dev (= 3.1.0)", "      test"),
        ("      bundler (>= 2.1)", "      bundler (>= 3.0)"),
        ("  test\n", "  test\n  test\n"),
        ("  extra\n", ""),
        ("    test (0.1.0)", "    orphan (1.2.3)\n    test (0.1.0)"),
        ("    test (0.1.0)", "    extra (1.2.3)\n    test (0.1.0)"),
        ("PLATFORMS\n", "PLATFORMS\n  ruby\n"),
        ("2.2.16", "2.2.16\n\nUNKNOWN"),
    ] {
        assert!(verify(MANIFEST, &LOCK.replace(old, new)).is_err(), "{old}");
    }
}

#[test]
fn direct_requirements_compare_canonical_operators_and_original_precision() {
    for (literal, recorded) in [
        ("1.9.2", "= 1.9.2"),
        ("=1.9.2", "= 1.9.2"),
        ("~>1.9", "~> 1.9"),
        (">=1.8", ">= 1.8"),
        ("!=1.9.1", "!= 1.9.1"),
    ] {
        let manifest = MANIFEST.replace("~> 1.2", literal);
        let lock = LOCK.replace("~> 1.2", recorded);
        assert!(verify(&manifest, &lock).is_ok());
        assert!(verify(&manifest, LOCK).is_err());
    }
    let manifest = MANIFEST.replace("~> 1.2", "1.9.2");
    for recorded in ["1.9.2", "=1.9.2", "= 1.9", "= 1.9.3", ">= 1.9.2"] {
        assert!(verify(&manifest, &LOCK.replace("~> 1.2", recorded)).is_err());
    }
    for invalid in ["", "*", "==1.9.2", "~1.2", "1.9.2-pre", "01.9.2"] {
        assert!(verify(&MANIFEST.replace("~> 1.2", invalid), LOCK).is_err());
    }
}

#[test]
fn exclusions_apply_to_direct_transitive_and_bundler_requirements() {
    let manifest = MANIFEST.replace("'< 4'", "'!=3.1.1'");
    let lock = LOCK
        .replace(">= 3.1.0, < 4", ">= 3.1.0, != 3.1.1")
        .replace("> 0.7, < 1", "> 0.7, != 0.8.4")
        .replace("bundler (>= 2.1)", "bundler (!= 2.2.15)");
    assert!(verify(&manifest, &lock).is_ok());
    let denied = manifest.replace("3.1.1", "3.1.0");
    assert!(verify(&denied, &lock.replace("3.1.1", "3.1.0")).is_err());
    assert!(verify(&manifest, &lock.replace("!= 0.8.4", "!= 0.8.3")).is_err());
    assert!(verify(&manifest, &lock.replace("!= 2.2.15", "!= 2.2.16")).is_err());
    let reversed = lock.replace(">= 3.1.0, != 3.1.1", "!= 3.1.1, >= 3.1.0");
    assert!(verify(&manifest, &reversed).is_err());
}
