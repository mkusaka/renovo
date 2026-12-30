//! Replay a stale initial ref listing against real Git transactions.
#![cfg(target_os = "linux")]
use serde_json::Value;
use std::{
    fs,
    io::Write,
    os::unix::fs::PermissionsExt,
    process::{Command, Stdio},
};

#[test]
fn competing_publication_is_only_acknowledged_for_an_identical_tree_and_parent() {
    for format in ["sha1", "sha256"] {
        let root = tempfile::tempdir().unwrap();
        let work = root.path();
        let git = |args: &[&str]| {
            let result = Command::new("git")
                .current_dir(work)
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
            assert!(result.status.success());
            String::from_utf8(result.stdout).unwrap().trim().to_owned()
        };
        git(&[
            "init",
            "-q",
            "-b",
            "main",
            &format!("--object-format={format}"),
        ]);
        let input = include_bytes!("../fixtures/mixed.json");
        let fixture: Value = serde_json::from_slice(input).unwrap();
        for (name, body) in fixture["files"].as_object().unwrap() {
            let file = work.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, body.as_str().unwrap()).unwrap();
        }
        git(&["add", "."]);
        git(&["commit", "-qm", "fixture"]);
        let base = git(&["rev-parse", "HEAD"]);
        let bin = tempfile::tempdir().unwrap();
        let shim = bin.path().join("git");
        // Only the initial listing is stale. All transactions and checks
        // are performed by Git, including refusal of a duplicate create.
        fs::write(
            &shim,
            r#"#!/bin/sh
case " $* " in
  *" for-each-ref "*)
    if [ ! -s "$0.seen" ]; then
      echo seen > "$0.seen"
      exit 0
    fi
    ;;
esac
exec /usr/bin/git "$@"
"#,
        )
        .unwrap();
        fs::set_permissions(&shim, fs::Permissions::from_mode(0o700)).unwrap();
        let publish = || {
            fs::write(bin.path().join("git.seen"), b"").unwrap();
            let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
                .args(["branch", "weekly", &base])
                .current_dir(work)
                .env("PATH", bin.path())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(input).unwrap();
            child.wait_with_output().unwrap()
        };
        let created: Value = serde_json::from_slice(&publish().stdout).unwrap();
        assert_eq!(created["created"], true);
        let reference = format!("refs/heads/{}", created["branch"].as_str().unwrap());
        let tip = created["commit"].as_str().unwrap();
        let replay = publish();
        assert!(replay.status.success());
        let report: Value = serde_json::from_slice(&replay.stdout).unwrap();
        assert_eq!(report["created"], false);
        assert_eq!(report["commit"], tip);
        let tree = git(&["rev-parse", &format!("{tip}^{{tree}}")]);
        let advanced = git(&["commit-tree", &tree, "-p", tip, "-m", "Advanced"]);
        git(&["update-ref", &reference, &advanced, tip]);
        let refused = publish();
        assert!(!refused.status.success() && refused.stdout.is_empty());
        assert_eq!(refused.stderr, b"renovo: branch diverged\n");
        assert_eq!(git(&["rev-parse", &reference]), advanced);
        assert_eq!(git(&["rev-parse", "HEAD"]), base);
    }
}
