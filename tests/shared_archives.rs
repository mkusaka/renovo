use renovo::{
    Dependency, Group, Update,
    lockfile::{
        batch::Release,
        shared::{Archive, verify_archives},
    },
};

// gzip -9 over a deterministic USTAR with package/package.json containing
// {"name":"probe","version":"1.1.1"} followed by a newline.
// The expected digest was generated independently with Python's hashlib.
const PAYLOAD: &str = "H4sIAAAAAAACA+3NsQoCMRCE4dQ+hWwtZ+KFK3ybeARRMQmJ2ojv7p4WgrWI4P9tMcM0W8J4CNu4LM/s9i0n82FWDd4/Ur2ntb5/9Wl3blj1Zm7NF5zbKVR9b/7TVVI4RllLqXkTZSGXWNsuJ11cpye3mQEAAAAAAAAAAAAAAAAA/J47eRm9cAAoAAA=";
const INTEGRITY: &str = "sha512-y+gn5fGLpV7tZpJVq2Aym4FCBlWLgJ0eTcXG6T5Zb2SHaEBVLB1VG70o3r0f/1xA6hefFG/Bulof76i0DMEoxw==";

fn archive() -> Archive {
    Archive {
        package: "probe".into(),
        tgz_base64: PAYLOAD.into(),
    }
}

fn plan() -> (Group, Vec<Release>) {
    let mut group = Group {
        name: "verified".into(),
        updates: Vec::new(),
    };
    let mut receipts = Vec::new();
    for file in ["web/package.json", "api/package.json"] {
        group.updates.push(Update {
            dep: Dependency {
                manager: "npm".into(),
                datasource: "npm".into(),
                file: file.into(),
                name: "probe".into(),
                current: "1.1.0".into(),
            },
            next: "1.1.1".into(),
        });
        receipts.push(Release::Npm {
            file: file.into(),
            package: "probe".into(),
            version: "1.1.1".into(),
            resolved: "https://registry.npmjs.org/probe/-/probe-1.1.1.tgz".into(),
            integrity: INTEGRITY.into(),
        });
    }
    (group, receipts)
}

#[test]
fn accepts_one_local_payload_for_all_users() {
    let (group, receipts) = plan();
    verify_archives(&group, &receipts, &[archive()]).unwrap();
    assert!(verify_archives(&group, &receipts, &[]).is_err());
    assert!(verify_archives(&group, &receipts, &[archive(), archive()]).is_err());
    let mut wrong = archive();
    wrong.package = "other".into();
    assert!(verify_archives(&group, &receipts, &[wrong]).is_err());
}

#[test]
fn rejects_tampering_noncanonical_encoding_and_oversize_without_echoing_input() {
    let (group, receipts) = plan();
    for value in [
        PAYLOAD.replacen("NsQo", "NsQp", 1),
        format!("{PAYLOAD}\n"),
        PAYLOAD.trim_end_matches('=').to_owned(),
        PAYLOAD.replace("AAA=", "AAB="),
        "A".repeat(12 * 1024 * 1024 + 1),
        "invalid!".into(),
    ] {
        let mut a = archive();
        a.tgz_base64 = value;
        let err = verify_archives(&group, &receipts, std::slice::from_ref(&a)).unwrap_err();
        assert!(!err.contains(&a.tgz_base64));
    }
    assert!(
        serde_json::from_str::<Archive>(r#"{"package":"probe","tgz_base64":"AAAA","path":"x"}"#)
            .is_err()
    );
}

#[test]
fn checks_per_user_receipts_and_complete_plan() {
    let (mut group, mut receipts) = plan();
    let first = group.updates[0].clone();
    let second = std::mem::replace(&mut group.updates[1], first);
    assert!(verify_archives(&group, &receipts, &[archive()]).is_err());
    group.updates[1] = second;
    assert!(verify_archives(&group, &receipts[..1], &[archive()]).is_err());
    for receipt in &mut receipts {
        let Release::Npm { integrity, .. } = receipt else {
            unreachable!()
        };
        *integrity = format!("sha512-{}==", "A".repeat(86));
    }
    assert!(verify_archives(&group, &receipts, &[archive()]).is_err());
}

#[test]
fn streams_across_block_boundaries_without_accepting_interior_padding() {
    // Raw gzip signature and 3072 zeroes exercise only the integrity layer.
    let (group, mut receipts) = plan();
    for receipt in &mut receipts {
        let Release::Npm { integrity, .. } = receipt else {
            unreachable!()
        };
        *integrity="sha512-qosUG0zoi+216bP60DbGIlO15CvtbYETmcJzrGRW7sFTswHmk5qEPfYQ+mlAEBN0kFyRcmxlZQfUqLbsp5vNFg==".into();
    }
    let mut item = archive();
    item.tgz_base64 = format!("H4sI{}", "A".repeat(4096));
    verify_archives(&group, &receipts, std::slice::from_ref(&item)).unwrap();
    item.tgz_base64.replace_range(4095..4096, "=");
    assert!(verify_archives(&group, &receipts, &[item]).is_err());
}

#[test]
fn verified_native_branch_requires_archives_before_writing_refs()
-> Result<(), Box<dyn std::error::Error>> {
    use serde_json::{Value, json};
    use std::{
        fs,
        io::Write,
        process::{Command, Stdio},
    };
    let dir = tempfile::tempdir()?;
    let git = |args: &[&str]| -> Result<String, Box<dyn std::error::Error>> {
        let out = Command::new("git")
            .current_dir(dir.path())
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
    };
    git(&["init", "-q", "-b", "main"])?;
    let manifest = r#"{"dependencies":{"probe":"1.1.0"}}"#;
    let lock=json!({"lockfileVersion":3,"packages":{
        "":{"dependencies":{"probe":"1.1.0"}},
        "node_modules/probe":{"version":"1.1.0","resolved":"https://registry.npmjs.org/probe/-/probe-1.1.0.tgz","integrity":format!("sha512-{}==","A".repeat(86))}
    }}).to_string();
    fs::write(dir.path().join("package.json"), manifest)?;
    fs::write(dir.path().join("package-lock.json"), &lock)?;
    git(&["add", "."])?;
    git(&["commit", "-qm", "base"])?;
    let base = git(&["rev-parse", "HEAD"])?;
    let mut request = json!({
        "snapshot":{"revision":base,"config":"{packageRules:[{matchManagers:['npm'],groupName:'weekly'}]}",
            "files":{"package.json":manifest,"package-lock.json":lock},
            "releases":{"npm:probe":["1.1.1"]}},
        "trusted":[{"manager":"npm","file":"package.json","package":"probe","version":"1.1.1",
            "resolved":"https://registry.npmjs.org/probe/-/probe-1.1.1.tgz","integrity":INTEGRITY}]
    });
    let invoke = |command: &str,
                  input: &Value|
     -> Result<std::process::Output, Box<dyn std::error::Error>> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .current_dir(dir.path())
            .args([command, "weekly", &base])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        child
            .stdin
            .take()
            .ok_or("missing stdin")?
            .write_all(&serde_json::to_vec(input)?)?;
        Ok(child.wait_with_output()?)
    };
    let command = "branch-npm-verified";
    assert!(!invoke(command, &request)?.status.success());
    request["archives"] = json!([archive()]);
    request["archives"][0]["tgz_base64"] = PAYLOAD.replacen("NsQo", "NsQp", 1).into();
    assert!(!invoke(command, &request)?.status.success());
    assert!(!invoke("branch-npm", &request)?.status.success());
    assert!(git(&["branch", "--list", "renovo/*"])?.is_empty());
    request["archives"] = json!([archive()]);
    let result = invoke(command, &request)?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: Value = serde_json::from_slice(&result.stdout)?;
    let commit = report["commit"].as_str().ok_or("commit")?;
    let updated = git(&["show", &format!("{commit}:package-lock.json")])?;
    assert!(updated.contains(INTEGRITY));
    assert_eq!(
        git(&["ls-tree", "--name-only", commit])?,
        "package-lock.json\npackage.json"
    );
    assert_eq!(git(&["rev-parse", "HEAD"])?, base);
    Ok(())
}
