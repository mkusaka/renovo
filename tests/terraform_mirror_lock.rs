//! A fixed Terraform filesystem mirror independently defines these exact h1-only proposals.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const BASE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BAD: &[u8] = b"renovo: invalid or unsupported Terraform mirror lock transaction\n";

fn fixture() -> Value {
    serde_json::from_str(include_str!("support/terraform_mirror_lock.json")).unwrap()
}

fn invoke(root: &Path, args: &[&str], input: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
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
        .write_all(&serde_json::to_vec(input).unwrap())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn verify(root: &Path, input: &Value) -> Output {
    invoke(
        root,
        &["verify-terraform-provider-lock", "mirror", BASE],
        input,
    )
}

fn held(root: &Path, input: &Value) {
    let result = verify(root, input);
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(result.stderr, BAD);
    assert!(result.stdout.is_empty());
}

fn accepted(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn exact_platform_roster_proposal_matches_all_independent_provider_locks() {
    let dir = tempfile::tempdir().unwrap();
    for case in fixture()["cases"].as_array().unwrap() {
        let input = &case["payload"];
        let expected = &case["expected"];
        let manifest = case["manifest"].as_str().unwrap();
        let result = accepted(verify(dir.path(), input));
        assert_eq!(&result, expected, "{}", case["name"]);
        let mut releases = serde_json::Map::new();
        for receipt in input["trusted"].as_array().unwrap() {
            let name = format!(
                "terraform-provider:{}",
                receipt["package"].as_str().unwrap()
            );
            let version = receipt["version"].as_str().unwrap();
            let options = releases
                .entry(name)
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .unwrap();
            if !options.iter().any(|value| value == version) {
                options.push(version.into());
            }
        }
        releases.insert(
            "github-releases:hashicorp/terraform".into(),
            json!(["1.17.3"]),
        );
        let snapshot =
            json!({"files":input["files"],"config":"{groupName:'mirror'}","releases":releases});
        let ordinary = invoke(dir.path(), &["plan"], &snapshot);
        assert_eq!(ordinary.status.code(), Some(1));
        assert_eq!(
            ordinary.stderr,
            b"renovo: Terraform provider lock verification required\n"
        );
        let mut manifest_only = snapshot.clone();
        manifest_only["files"] = json!({(manifest):input["files"][manifest]});
        let selected = accepted(invoke(dir.path(), &["plan"], &manifest_only));
        let group = &selected["groups"][0];
        let actual = group["jobs"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|job| job["updates"].as_array().unwrap().iter().cloned())
            .collect::<Vec<_>>();
        assert_eq!(
            actual,
            input["group"]["updates"].as_array().unwrap().clone()
        );
        let mut replan = snapshot;
        replan["files"] = result.clone();
        assert_eq!(
            accepted(invoke(dir.path(), &["plan"], &replan))["groups"],
            json!([])
        );
        let mut stale = input.clone();
        stale["files"] = result;
        held(dir.path(), &stale);
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn exact_complete_platform_receipts_archive_hashes_and_lock_identity_are_required() {
    let dir = tempfile::tempdir().unwrap();
    let document = fixture();
    let original = &document["cases"][0]["payload"];
    for case in 0..22 {
        let mut input = original.clone();
        match case {
            0 => {
                input["trusted"].as_array_mut().unwrap().pop();
            }
            1 => {
                let duplicate = input["trusted"][0].clone();
                input["trusted"].as_array_mut().unwrap().push(duplicate);
            }
            2 => input["trusted"][0]["platform"] = "darwin_amd64".into(),
            3 => input["trusted"][0]["zip_sha256"] = "a".repeat(64).into(),
            4 => input["trusted"][0]["zip_base64"] = "wrong".into(),
            5 => input["trusted"][0]["content_hash"] = input["trusted"][1]["content_hash"].clone(),
            6 => input["trusted"][0]["files_base64"]["LICENSE.txt"] = "YQ==".into(),
            7 => input["platforms"] = json!(["linux_arm64", "linux_amd64"]),
            8 => input["platforms"] = json!(["linux_amd64"]),
            9 => input["platforms"] = json!(["linux_amd64", "linux_amd64"]),
            10 => input["platforms"] = json!(["linux_amd64", "other"]),
            11 => input["trusted"][0]["package"] = "other/alpha".into(),
            12 => input["revision"] = "b".repeat(40).into(),
            13 => input["group"]["updates"][0]["dep"]["datasource"] = "terraform-module".into(),
            14 => input["group"]["updates"][0]["dep"]["current"] = "0.9.0".into(),
            15 => input["files"]["extra.tf"] = "terraform {}\n".into(),
            16 => {
                input["files"]["main.tf"] = input["files"]["main.tf"]
                    .as_str()
                    .unwrap()
                    .replace("fixture/alpha", "unknown.example/fixture/alpha")
                    .into()
            }
            17 => {
                input["files"]["main.tf"] = input["files"]["main.tf"]
                    .as_str()
                    .unwrap()
                    .replace("version = \"1.0.0\"", "version = \"~> 1.0\"")
                    .into()
            }
            18 => {
                input["files"][".terraform.lock.hcl"] = input["files"][".terraform.lock.hcl"]
                    .as_str()
                    .unwrap()
                    .replace("constraints = \"1.0.0\"", "constraints = \"~> 1.0\"")
                    .into()
            }
            19 => {
                input["files"][".terraform.lock.hcl"] = input["files"][".terraform.lock.hcl"]
                    .as_str()
                    .unwrap()
                    .replacen("h1:", "zh:", 1)
                    .into()
            }
            20 => {
                let sum = input["files"][".terraform.lock.hcl"].as_str().unwrap();
                let removed = input["trusted"][0]["content_hash"].as_str().unwrap();
                input["files"][".terraform.lock.hcl"] =
                    sum.replace(&format!("    \"{removed}\",\n"), "").into();
            }
            _ => input["trusted"][0]["unexpected"] = true.into(),
        }
        held(dir.path(), &input);
    }
    // Even self-consistent raw ZIP and h1 digests cannot admit a wrong
    // provider/version, unsafe path, case-alias, or missing provider file.
    for evidence in document["bad_evidence"].as_array().unwrap() {
        let mut data = original.clone();
        data["trusted"][4] = evidence.clone();
        held(dir.path(), &data);
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}
