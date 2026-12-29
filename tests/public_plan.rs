use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn public_plan_preflights_every_permit_and_never_prints_rejected_names() {
    let base: Value = serde_json::from_str(include_str!("../fixtures/public-plan.json")).unwrap();
    for change in [
        "mixed",
        "unapproved",
        "duplicated",
        "wrong-manager",
        "url",
        "missing",
        "token",
    ] {
        let mut input = base.clone();
        match change {
            "mixed" => input["snapshot"]["releases"] = json!({"npm:picocolors":["1.1.1"]}),
            "unapproved" => input["permits"][0]["package"] = json!("other"),
            "duplicated" => input["permits"] = json!([base["permits"][0], base["permits"][0]]),
            "wrong-manager" => input["permits"][0]["manager"] = json!("dockerfile"),
            "url" => input["permits"][0]["url"] = json!("https://example.invalid"),
            "missing" => input["permits"] = json!([]),
            _ => input["bearer"] = json!("untrusted"),
        }
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .env_clear()
            .arg("plan-public")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(&input).unwrap())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        let err = String::from_utf8(result.stderr).unwrap();
        assert!(matches!(
            err.trim(),
            "renovo: invalid public plan"
                | "renovo: public lookup not approved"
                | "renovo: public plan requires empty releases"
        ));
    }
}

#[test]
fn streamed_requests_keep_the_original_size_limit_before_any_lookup() {
    let mut request =
        serde_json::from_str::<Value>(include_str!("../fixtures/public-plan.json")).unwrap();
    request["snapshot"]["releases"] = json!({"npm:picocolors":["1.1.1"]});
    let mut bytes = serde_json::to_vec(&request).unwrap();
    for (length, expected) in [
        (1 << 20, "public plan requires empty releases"),
        (16 << 20, "public plan requires empty releases"),
        ((16 << 20) + 1, "snapshot exceeds 16 MiB"),
    ] {
        bytes.resize(length, b' ');
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .env_clear()
            .arg("plan-public")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(&bytes).unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(!result.status.success());
        assert!(result.stdout.is_empty());
        assert_eq!(
            String::from_utf8(result.stderr).unwrap().trim(),
            format!("renovo: {expected}")
        );
    }
}
