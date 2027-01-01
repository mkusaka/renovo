//! Local supplied metadata can be sufficient for a specific plan and
//! insufficient for another. Check both commands against the same group
//! so a failed patch cannot be explained by an invented group name.
use super::cli;
use serde_json::Value;

pub fn held(input: &Value, ready: &Value, reason: &str) {
    let name = ready["name"].as_str().unwrap();
    for args in [&["plan"][..], &["patch", name][..]] {
        let out = cli::invoke(args, input);
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert_eq!(out.status.code(), Some(1), "{args:?}: {stderr}");
        assert!(out.stdout.is_empty(), "{args:?} returned a partial result");
        assert_eq!(stderr.trim(), format!("renovo: {reason}"), "{args:?}");
    }
}
