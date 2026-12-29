//! Cross-check a single manifest against three *independent* synthetic projects.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    io::{Seek, Write},
    process::Command,
};

const MANIFEST: &str =
    r#"{"name":"demo","version":"1.0.0","devDependencies":{"alpha":"^1.0.0","extra":"~1.2.0"}}"#;

fn locks() -> [(&'static str, String); 3] {
    let integrity = format!("sha512-{}", STANDARD.encode([1; 64]));
    let registry = "https://registry.npmjs.org";
    let mut packages = json!({"":serde_json::from_str::<Value>(MANIFEST).unwrap()});
    for name in ["alpha", "extra"] {
        packages[format!("node_modules/{name}")] = json!({"version":"1.2.3","resolved":format!("{registry}/{name}/-/{name}-1.2.3.tgz"),"integrity":integrity,"dev":true});
    }
    let npm=json!({"name":"demo","version":"1.0.0","packages":packages,"lockfileVersion":3,"requires":true}).to_string();
    let pnpm = format!(
        "lockfileVersion: '9.0'

settings:
  autoInstallPeers: true
  excludeLinksFromLockfile: false

importers:

  .:
    devDependencies:
      alpha:
        specifier: ^1.0.0
        version: 1.2.3
      extra:
        specifier: ~1.2.0
        version: 1.2.3

packages:

  alpha@1.2.3:
    resolution: {{integrity: {integrity}}}

  extra@1.2.3:
    resolution: {{integrity: {integrity}}}

snapshots:

  alpha@1.2.3: {{}}

  extra@1.2.3: {{}}
"
    );
    let digest = "aa".repeat(20);
    let yarn = format!(
        r#"# Example lockfile
# yarn lockfile v1

alpha@^1.0.0:
  version "1.2.3"
  resolved "https://registry.yarnpkg.com/alpha/-/alpha-1.2.3.tgz#{digest}"
  integrity {integrity}

extra@~1.2.0:
  version "1.2.3"
  resolved "https://registry.yarnpkg.com/extra/-/extra-1.2.3.tgz#{digest}"
  integrity {integrity}
"#
    );
    [("npm", npm), ("pnpm", pnpm), ("yarn", yarn)]
}

fn run(command: &str, mode: &str, input: &Value) -> Option<Value> {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(input.to_string().as_bytes()).unwrap();
    file.rewind().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .args([command, mode])
        .stdin(file)
        .output()
        .unwrap();
    if out.status.success() {
        assert!(out.stderr.is_empty());
        Some(serde_json::from_slice(&out.stdout).unwrap())
    } else {
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        None
    }
}

#[test]
fn manager_boundaries_preserve_the_same_selected_manifest() {
    let graphs = locks();
    let config = r#"{extends:['config:best-practices'],npm:{rangeStrategy:'replace'},packageRules:[{matchDepTypes:['devDependencies'],matchDepNames:['extra'],rangeStrategy:'bump'}]}"#;
    for (manager, lock) in &graphs {
        let mut req = json!({"schema":1,"manifest":MANIFEST,"lock":lock,"config":config});
        let preview = format!("preview-{manager}-dev-pins");
        assert!(run(&preview, "--policy", &req).is_none());
        let selected = run(&preview, "--selected", &req).unwrap();
        assert_eq!(selected["manifest"], MANIFEST.replace("^1.0.0", "1.2.3"));
        assert_eq!(selected["excluded_declarations"], 1);
        req["candidate_manifest"] = selected["manifest"].clone();
        req["candidate_lock"] = selected["lock"].clone();
        for (target, _) in &graphs {
            let result = run(&format!("verify-{target}-dev-pins"), "--selected", &req);
            if manager == target {
                assert_eq!(
                    result.unwrap(),
                    json!({"schema":1,"pins":1,"repeat_pins":0,"full_config_supported":false,"excluded_declarations":1})
                );
            } else {
                assert!(result.is_none());
            }
        }
    }
}

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn isolated(dir: &std::path::Path, program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0");
    if program == env!("CARGO_BIN_EXE_renovo")
        && let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE")
    {
        cmd.env("LLVM_PROFILE_FILE", profile);
    }
    cmd
}

fn git(dir: &std::path::Path, args: &[&str]) -> Result<String> {
    let out = isolated(dir, "git")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .output()?;
    assert!(out.status.success());
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}

fn approval_trial(manager: &str, original: &str, selected: bool) -> Result<()> {
    use std::fs;
    let temp = tempfile::tempdir()?;
    let repo = temp.path().join("repo");
    let review = temp.path().join("review");
    fs::create_dir(&repo)?;
    fs::create_dir(&review)?;
    let lock = match manager {
        "yarn" => "yarn.lock",
        "npm" => "package-lock.json",
        "pnpm" => "pnpm-lock.yaml",
        _ => unreachable!(),
    };
    let (mode, format, config) = if selected {
        (
            "selected",
            "sha256",
            "// π\r\n{extends:['config:best-practices'],packageRules:[{matchDepNames:['extra'],rangeStrategy:'bump'}]}\r\n",
        )
    } else {
        ("all", "sha1", "{extends:[':pinDevDependencies']}\n")
    };
    // These literals are independent of every preview, worker and CLI output.
    let expected = |text: &str| {
        let first = text.replace("^1.0.0", "1.2.3");
        if selected {
            first
        } else {
            first.replace("~1.2.0", "1.2.3")
        }
    };
    let manifest_after = expected(MANIFEST);
    let lock_after = expected(original);
    git(
        &repo,
        &[
            "init",
            "-q",
            "--template=",
            &format!("--object-format={format}"),
        ],
    )?;
    assert!(git(&repo, &["remote"])?.is_empty());
    for (name, contents) in [
        ("package.json", MANIFEST),
        (lock, original),
        ("renovate.json5", config),
    ] {
        fs::write(repo.join(name), contents)?;
        fs::write(review.join(name), contents)?;
    }
    fs::write(review.join("approved-manifest"), &manifest_after)?;
    fs::write(review.join("approved-lock"), &lock_after)?;
    git(&repo, &["add", "--", "."])?;
    git(&repo, &["commit", "-qm", "Base"])?;
    let base = git(&repo, &["rev-parse", "HEAD"])?;
    let script = fs::canonicalize("scripts/review_pin_digest.py")?;
    let computed = isolated(&review, "python3")
        .args(["-I", "-B"])
        .arg(script)
        .args([
            "--manager",
            manager,
            "--mode",
            mode,
            "--base",
            &base,
            "--original-manifest",
            "package.json",
            "--original-lock",
            lock,
            "--config",
            "renovate.json5",
            "--approved-manifest",
            "approved-manifest",
            "--approved-lock",
            "approved-lock",
        ])
        .output()?;
    assert!(computed.status.success() && computed.stderr.is_empty());
    let approval = String::from_utf8(computed.stdout)?;
    assert_eq!(approval.trim().len(), 64);
    let propose = |revision: &str, candidate: &str| -> Result<std::process::Output> {
        let mut input = tempfile::tempfile()?;
        let request =
            json!({"schema":1,"candidate_manifest":manifest_after,"candidate_lock":candidate});
        input.write_all(request.to_string().as_bytes())?;
        input.rewind()?;
        let mut cmd = isolated(&repo, env!("CARGO_BIN_EXE_renovo"));
        cmd.args([
            &format!("branch-{manager}-dev-pins"),
            revision,
            approval.trim(),
        ])
        .stdin(input);
        if selected {
            cmd.arg("--selected");
        }
        Ok(cmd.output()?)
    };
    let before = git(&repo, &["show-ref"])?;
    let altered = propose(&base, &format!("{lock_after} "))?;
    assert_eq!(altered.status.code(), Some(1));
    assert!(altered.stdout.is_empty());
    assert_eq!(git(&repo, &["show-ref"])?, before);
    let mut commit = Value::Null;
    for created in [true, false] {
        let result = propose(&base, &lock_after)?;
        assert!(result.status.success() && result.stderr.is_empty());
        let report: Value = serde_json::from_slice(&result.stdout)?;
        assert_eq!(report["created"], created);
        if created {
            commit = report["commit"].clone();
        } else {
            assert_eq!(report["commit"], commit);
        }
    }
    assert_eq!(git(&repo, &["rev-parse", "HEAD"])?, base);
    git(
        &repo,
        &["commit", "--allow-empty", "-qm", "Same files on a new base"],
    )?;
    let next = git(&repo, &["rev-parse", "HEAD"])?;
    let refs = git(&repo, &["show-ref"])?;
    for revision in [&base, &next] {
        let rejected = propose(revision, &lock_after)?;
        assert_eq!(rejected.status.code(), Some(1));
        assert!(rejected.stdout.is_empty());
    }
    assert_eq!(git(&repo, &["show-ref"])?, refs);
    Ok(())
}

#[test]
fn operator_hashes_bind_all_three_local_review_commands_to_the_exact_commit() -> Result<()> {
    for (manager, lock) in locks() {
        for selected in [false, true] {
            approval_trial(manager, &lock, selected)?;
        }
    }
    Ok(())
}
