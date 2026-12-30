//! Inert Bundler graph evidence. No gems are downloaded.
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

#[test]
fn ruby_version_is_optional_only_as_a_matched_pair() {
    let manifest = MANIFEST.replace("ruby \"3.2.1\"\n", "");
    let lock = LOCK.replace("RUBY VERSION\n   ruby 3.2.1p70\n\n", "");
    let original = serde_json::to_value(verify(MANIFEST, LOCK).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_value(verify(&manifest, &lock).unwrap()).unwrap(),
        original
    );
    assert!(verify(&manifest, LOCK).is_err());
    assert!(verify(MANIFEST, &lock).is_err());
    assert!(verify(&format!("{manifest}ruby ENV.fetch('VERSION')\n"), &lock).is_err());
    for invalid in [
        "",
        "3.2.1",
        "3.2.1p",
        "3.2.1p70p0",
        "3.2.1p70\n\nRUBY VERSION\n   ruby 3.2.1p70",
    ] {
        assert!(verify(MANIFEST, &LOCK.replace("3.2.1p70", invalid)).is_err());
    }
}

#[test]
fn portable_inventory_matches_every_selected_gem_without_trusting_the_hashes() {
    let manifest = "source 'https://rubygems.org'\ngem 'app', '1.2.3'\n";
    let lock = "GEM
  remote: https://rubygems.org/
  specs:
    app (1.2.3)
      helper (~> 2)
    helper (2.1.0)

PLATFORMS
  ruby
  x86_64-linux-gnu

DEPENDENCIES
  app (= 1.2.3)

BUNDLED WITH
   4.0.1
";
    let rows = format!("  app (1.2.3)\n  helper (2.1.0) sha256={}", "c".repeat(64));
    let inventory = |body: &str| {
        lock.replace(
            "BUNDLED WITH",
            &format!("CHECKSUMS\n{body}\n\nBUNDLED WITH"),
        )
    };
    let candidate = inventory(&rows);
    let expected = json!({"schema":1,"direct":1,"unversioned":0,"platform_without_spec":0,"specs":2,"edges":1});
    for body in [
        lock.to_owned(),
        candidate.clone(),
        inventory("  app (1.2.3)\n  helper (2.1.0)"),
        candidate.replace(&"c".repeat(64), &"a".repeat(64)),
        candidate.replace("  ruby\n", ""),
        candidate.replace("x86_64-linux-gnu", "x86_64-linux-musl"),
        candidate.replace("x86_64-linux-gnu", "aarch64-linux-gnu\n  aarch64-linux"),
    ] {
        assert_eq!(
            serde_json::to_value(verify(manifest, &body).unwrap()).unwrap(),
            expected
        );
    }
    for body in [
        "  app (1.2.3)".to_owned(),
        rows.replace("helper", "other"),
        rows.replace("2.1.0", "2.1.1"),
        rows.replace("sha256=", "sha512="),
        rows.replace(&"c".repeat(64), &"C".repeat(64)),
        rows.replace(&"c".repeat(64), &"a".repeat(63)),
        format!("{rows}\n  helper (2.1.0)"),
        "  helper (2.1.0)\n  app (1.2.3)".to_owned(),
        format!("{rows}\n\nCHECKSUMS\n{rows}"),
    ] {
        assert!(verify(manifest, &inventory(&body)).is_err());
    }
    for body in [
        candidate.replace("x86_64-linux-gnu", "ruby"),
        candidate.replace("x86_64-linux-gnu", "x86_64-linux\n  aarch64-linux"),
        candidate.replace("x86_64-linux-gnu", "unknown"),
        candidate.replace("x86_64-linux-gnu", "x86_64-linux-gnu\n  x86_64-linux-musl"),
        candidate.replace("4.0.1", "2.5.0"),
        candidate.replace("2.1.0", "2.1.0-x86_64-linux"),
        lock.replace("2.1.0", "2.1.0-x86_64-linux"),
    ] {
        assert!(verify(manifest, &body).is_err());
    }
}
