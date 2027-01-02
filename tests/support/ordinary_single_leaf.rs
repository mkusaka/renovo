//! Single selected leaf publication using existing independent synthetic files.
//! No package runtime, resolver, or publication beyond disposable local Git.
use serde_json::Value;
use std::fs;

use super::transaction::{cli, git};

pub fn commit(mut request: Value, expected: &Value, verify: &str, branch: &str) {
    for format in ["sha1", "sha256"] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        git(
            path,
            &["init", "-q", "-b", "main", "--object-format", format],
        );
        let files = request["files"].as_object().unwrap().clone();
        for (name, body) in &files {
            fs::write(path.join(name), body.as_str().unwrap()).unwrap();
        }
        git(path, &["add", "."]);
        git(path, &["commit", "-qm", "initial"]);
        assert_eq!(
            git(path, &["rev-parse", "--show-object-format"]).trim(),
            format
        );
        let base = git(path, &["rev-parse", "HEAD"]);
        request["revision"] = base.trim().into();
        let refs = git(path, &["show-ref"]);
        let index = fs::read(path.join(".git/index")).unwrap();
        let verified = cli(path, verify, "weekly", &request);
        assert!(verified.status.success() && verified.stderr.is_empty());
        assert_eq!(
            serde_json::from_slice::<Value>(&verified.stdout).unwrap(),
            *expected
        );
        assert_eq!(git(path, &["show-ref"]), refs);

        let result = cli(path, branch, "weekly", &request);
        assert!(result.status.success() && result.stderr.is_empty());
        let report: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(report["created"], true);
        let commit = report["commit"].as_str().unwrap();
        assert_eq!(git(path, &["rev-parse", &format!("{commit}^")]), base);
        let diff = git(
            path,
            &["diff-tree", "--no-commit-id", "--name-only", "-r", commit],
        );
        let mut paths: Vec<&str> = diff.lines().collect();
        paths.sort_unstable();
        let mut expected_paths: Vec<&str> = expected
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        expected_paths.sort_unstable();
        assert_eq!(paths, expected_paths);
        for (name, body) in expected.as_object().unwrap() {
            assert_eq!(git(path, &["show", &format!("{commit}:{name}")]), *body);
        }
        let first_refs = git(path, &["show-ref"]);
        let retry = cli(path, branch, "weekly", &request);
        assert!(retry.status.success() && retry.stderr.is_empty());
        let repeated: Value = serde_json::from_slice(&retry.stdout).unwrap();
        assert_eq!(repeated["created"], false);
        assert_eq!(repeated["commit"], commit);
        assert_eq!(git(path, &["show-ref"]), first_refs);
        assert_eq!(git(path, &["rev-parse", "HEAD"]), base);
        assert_eq!(fs::read(path.join(".git/index")).unwrap(), index);
        for (name, body) in &files {
            assert_eq!(fs::read_to_string(path.join(name)).unwrap(), *body);
        }
        assert!(git(path, &["status", "--porcelain"]).is_empty());
    }
}
