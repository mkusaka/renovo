//! Fixed existing Go SDK captures exercised through the ordinary instrumented
//! executable. No SDK call, module fetch, compilation, or external operation.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

const APP: &str = "package project\nimport (\"example.invalid/top\";\"example.invalid/keep\")\nvar _ = top.Value\nvar _ = keep.Value\n";
const ONE: &[u8] = include_bytes!("../fixtures/go-mvs-ordinary-sdk-1.27.5.reference.json");
const TWO: &[u8] = include_bytes!("../fixtures/go-mvs-multilevel-sdk-1.27.5.reference.json");

struct Local {
    root: tempfile::TempDir,
}

impl Local {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("home")).unwrap();
        fs::create_dir(root.path().join("repo")).unwrap();
        Self { root }
    }

    fn repo(&self) -> std::path::PathBuf {
        self.root.path().join("repo")
    }

    fn command(&self, binary: impl AsRef<Path>) -> Command {
        let mut c = Command::new(binary.as_ref());
        c.current_dir(self.repo())
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", self.root.path().join("home"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            )
            .env("GIT_TERMINAL_PROMPT", "0")
            .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|f| ("LLVM_PROFILE_FILE", f)));
        c
    }

    fn git(&self, args: &[&str]) -> Vec<u8> {
        let out = self
            .command("git")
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
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    }

    fn git_text(&self, args: &[&str]) -> String {
        String::from_utf8(self.git(args)).unwrap().trim().to_owned()
    }

    fn write(&self, file: &str, text: &str) {
        fs::write(self.repo().join(file), text).unwrap();
    }

    fn invoke(&self, args: &[&str], q: &Value) -> Value {
        let mut child = self
            .command(env!("CARGO_BIN_EXE_renovo"))
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(q).unwrap())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success() && out.stderr.is_empty(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

fn ordinary(format: &str, data: &[u8], sha: &str, kind: &str, expected_receipts: usize) {
    assert_eq!(format!("{:x}", Sha256::digest(data)), sha);
    let source: Value = serde_json::from_slice(data).unwrap();
    let files = json!({"go.mod":source["old"]["mod"],"go.sum":source["old"]["sums"]});
    let expected = json!({"go.mod":source["new"]["mod"],"go.sum":source["new"]["sums"]});
    let trusted: Vec<_> = source["receipts"].as_array().unwrap().iter().map(|r| json!({
        "module":r["module"],"version":r["version"],"zip_sum":r["zip_sum"],
        "mod_sum":r["mod_sum"],"dependencies":r["dependencies"],"files_base64":r["files_base64"],
        "source_complete":true
    })).collect();
    assert_eq!(trusted.len(), expected_receipts);
    let local = Local::new();
    for (path, text) in files.as_object().unwrap() {
        local.write(path, text.as_str().unwrap());
    }
    local.write("project.go", APP);
    local.write("README.md", "base\n");
    local.write("notes.txt", "base\n");
    local.git(&[
        "init",
        "-q",
        "-b",
        "main",
        &format!("--object-format={format}"),
    ]);
    local.git(&["add", "."]);
    local.git(&["commit", "-qm", "base"]);
    let base = local.git_text(&["rev-parse", "HEAD"]);
    let q = json!({"revision":base,"files":files,"group":{"name":"go-mvs","updates":[{
        "dep":{"manager":"gomod","datasource":"go","file":"go.mod","name":"example.invalid/top","current":"v1.0.0"},
        "next":"v1.1.0"}]},"trusted":trusted});
    let verify = format!("verify-{kind}");
    assert_eq!(local.invoke(&[&verify, "go-mvs", &base], &q), expected);
    assert_eq!(local.git_text(&["rev-parse", "HEAD"]), base);
    assert!(local.git(&["status", "--porcelain"]).is_empty());
    // Preserve ordinary uncommitted edits independently from the exact
    // recorded base, while rendering and recording the intended pair.
    local.write("go.mod", "dirty manifest\n");
    local.write("go.sum", "dirty sum\n");
    local.write("README.md", "dirty readme\n");
    local.write("notes.txt", "staged note\n");
    local.git(&["add", "notes.txt"]);
    let status = local.git(&["status", "--porcelain"]);
    let index = local.git_text(&["write-tree"]);
    let branch = format!("branch-{kind}");
    let created = local.invoke(&[&branch, "go-mvs", &base], &q);
    assert_eq!(created["created"], true);
    let commit = created["commit"].as_str().unwrap();
    let tree = local.git_text(&["show", "-s", "--format=%T", commit]);
    assert_eq!(created["branch"], format!("renovo/{base}/{tree}"));
    assert_eq!(local.git_text(&["show", "-s", "--format=%P", commit]), base);
    assert_eq!(
        local.git_text(&["diff", "--name-only", &base, commit]),
        "go.mod\ngo.sum"
    );
    for (path, text) in expected.as_object().unwrap() {
        assert_eq!(
            local.git(&["show", &format!("{commit}:{path}")]),
            text.as_str().unwrap().as_bytes()
        );
    }
    for (file, text) in [
        ("project.go", APP),
        ("README.md", "base\n"),
        ("notes.txt", "base\n"),
    ] {
        assert_eq!(
            local.git(&["show", &format!("{commit}:{file}")]),
            text.as_bytes()
        );
    }
    let retry = local.invoke(&[&branch, "go-mvs", &base], &q);
    assert_eq!(retry["created"], false);
    assert_eq!(retry["commit"], commit);
    let stage = format!("stage-check-{kind}");
    let receipt = json!({"files":2,"revision":base,"tree":tree,"commit":commit,"reviewed_only":true,"remote_stage":false});
    assert_eq!(
        local.invoke(&[&stage, "go-mvs", &base, &tree, commit], &q),
        receipt
    );
    assert_eq!(
        local.invoke(&["withdraw-local", &base, &tree, commit], &json!({}))["restored"],
        false
    );
    let restore = format!("restore-{kind}");
    assert_eq!(
        local.invoke(&[&restore, "go-mvs", &base, &tree, commit], &q),
        json!({"restored":true,"commit":commit})
    );
    assert_eq!(
        local.invoke(&[&stage, "go-mvs", &base, &tree, commit], &q),
        receipt
    );
    assert_eq!(local.git(&["status", "--porcelain"]), status);
    assert_eq!(local.git_text(&["write-tree"]), index);
    assert_eq!(local.git_text(&["rev-parse", "HEAD"]), base);
    assert_eq!(
        fs::read(local.repo().join("README.md")).unwrap(),
        b"dirty readme\n"
    );
    assert_eq!(
        fs::read(local.repo().join("notes.txt")).unwrap(),
        b"staged note\n"
    );
}

#[test]
fn one_indirect_ordinary_update_preserves_exact_checksum_history_and_committed_pair() {
    for format in ["sha1", "sha256"] {
        ordinary(
            format,
            ONE,
            "84a847c207bb044883b6825056d271897c111eada3433f190300bdc57bc873a6",
            "go-mvs-sums",
            5,
        );
    }
}

#[test]
fn two_indirect_ordinary_update_preserves_exact_checksum_history_and_committed_pair() {
    for format in ["sha1", "sha256"] {
        ordinary(
            format,
            TWO,
            "b96182b4515ba77f535f36e4151abe69eedfa697de404cd49350291a3b18e236",
            "go-mvs-multilevel-sums",
            7,
        );
    }
}
