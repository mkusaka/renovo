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
        .env("PATH", std::env::var_os("PATH").unwrap())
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

const BRANCH_HOLD: &[u8] = b"renovo: Terraform mirror branch publication failed\n";

fn git_bytes(root: &Path, args: &[&str]) -> Vec<u8> {
    let out = Command::new("git")
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_TERMINAL_PROMPT", "0")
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
    assert!(out.status.success(), "{args:?}");
    out.stdout
}

fn git(root: &Path, args: &[&str]) -> String {
    String::from_utf8(git_bytes(root, args))
        .unwrap()
        .trim()
        .to_owned()
}

fn write(root: &Path, path: &str, source: &str) {
    let dest = root.join(path);
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    fs::write(dest, source).unwrap();
}

fn no_input(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap()
}

fn init(root: &Path, data: &mut Value, object: &str) -> String {
    git(
        root,
        &[
            "init",
            "-q",
            "-b",
            "main",
            &format!("--object-format={object}"),
        ],
    );
    for (path, source) in data["files"].as_object().unwrap() {
        write(root, path, source.as_str().unwrap());
    }
    write(root, "README.md", "fixture\n");
    write(root, "notes.txt", "fixture\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    data["revision"] = base.clone().into();
    base
}

fn branch(root: &Path, data: &Value, base: &str) -> Output {
    invoke(
        root,
        &["branch-terraform-provider-lock", "mirror", base],
        data,
    )
}

fn branch_held(root: &Path, data: &Value, base: &str, diagnostic: &[u8]) {
    let refs = git(root, &["show-ref"]);
    let status = git(root, &["status", "--porcelain"]);
    let index = git(root, &["write-tree"]);
    let out = branch(root, data, base);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stderr, diagnostic);
    assert!(out.stdout.is_empty());
    assert_eq!(git(root, &["show-ref"]), refs);
    assert_eq!(git(root, &["status", "--porcelain"]), status);
    assert_eq!(git(root, &["write-tree"]), index);
}

#[test]
fn exact_reviewed_mirror_local_branch_binds_full_platform_pair_and_dirty_state() {
    let document = fixture();
    for (index, case) in document["cases"].as_array().unwrap().iter().enumerate() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut data = case["payload"].clone();
        let base = init(
            root,
            &mut data,
            if index.is_multiple_of(2) {
                "sha1"
            } else {
                "sha256"
            },
        );
        let manifest = case["manifest"].as_str().unwrap();
        let lock = case["lock"].as_str().unwrap();
        let expected = accepted(invoke(
            root,
            &["verify-terraform-provider-lock", "mirror", &base],
            &data,
        ));
        assert_eq!(expected, case["expected"]);
        write(root, manifest, "dirty Terraform manifest\n");
        write(root, lock, "dirty Terraform lock\n");
        write(root, "README.md", "dirty readme\n");
        write(root, "notes.txt", "staged note\n");
        git(root, &["add", "notes.txt"]);
        let status = git(root, &["status", "--porcelain"]);
        let index_tree = git(root, &["write-tree"]);
        let result = accepted(branch(root, &data, &base));
        assert_eq!(result["created"], true);
        let commit = result["commit"].as_str().unwrap();
        let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
        assert_eq!(git(root, &["show", "-s", "--format=%P", commit]), base);
        assert_eq!(result["branch"], format!("renovo/{base}/{tree}"));
        for path in [manifest, lock] {
            assert_eq!(
                git_bytes(root, &["show", &format!("{commit}:{path}")]),
                expected[path].as_str().unwrap().as_bytes()
            );
        }
        let changed = git(root, &["diff", "--name-only", &base, commit]);
        let mut expected_paths = vec![manifest, lock];
        expected_paths.sort_unstable();
        assert_eq!(changed.lines().collect::<Vec<_>>(), expected_paths);
        let retry = accepted(branch(root, &data, &base));
        assert_eq!(retry["created"], false);
        assert_eq!(retry["commit"], commit);
        let stage = no_input(root, &["stage-check", &base, &tree, commit]);
        assert_eq!(stage.status.code(), Some(1));
        assert_eq!(
            stage.stderr,
            b"renovo: remote state differs from approval\n"
        );
        assert!(stage.stdout.is_empty());
        let withdrawn = accepted(no_input(root, &["withdraw-local", &base, &tree, commit]));
        assert_eq!(withdrawn["restored"], false);
        let restored = no_input(root, &["restore-local", &base, &tree, commit]);
        assert_eq!(restored.status.code(), Some(1));
        assert_eq!(
            restored.stderr,
            b"renovo: Terraform provider lock verification required\n"
        );
        assert!(restored.stdout.is_empty());
        assert_eq!(
            git(
                root,
                &["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")]
            ),
            commit
        );
        branch_held(root, &data, &base, BRANCH_HOLD);
        assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
        assert_eq!(git(root, &["status", "--porcelain"]), status);
        assert_eq!(git(root, &["write-tree"]), index_tree);
    }
}

#[test]
fn hidden_alternate_terraform_roots_configuration_and_state_hold_local_branch() {
    let document = fixture();
    let case = &document["cases"][1];
    for extra in [
        "other/main.tf",
        "service/extra.tf",
        "service/override.tf",
        "service/main.tf.json",
        "service/prod.tfvars",
        "service/prod.tfvars.json",
        ".terraform.lock.hcl",
        "service/.terraform/plugin-cache/provider",
        ".terraformrc",
        "terraform.rc",
        ".terraform.d/plugins/provider",
        "service/terraform.tfstate",
        "service/terraform.tfstate.backup",
        "terraform.tfstate.d/workspace/state",
        "service/state.tfplan",
        "terragrunt.hcl",
        "other/root.hcl",
        ".terraform-version",
        ".tool-versions",
        "modules/example/README.md",
        "SERVICE/extra.txt",
        "README.MD",
        "service/aux.txt",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut data = case["payload"].clone();
        init(root, &mut data, "sha1");
        if root.join(extra).exists()
            || (extra.starts_with("SERVICE/") && root.join("SERVICE").is_dir())
            || (cfg!(windows) && extra.ends_with("/aux.txt"))
        {
            continue;
        }
        write(root, extra, "unreviewed tracked fixture\n");
        git(root, &["add", "--", extra]);
        git(root, &["commit", "-qm", "hidden"]);
        let base = git(root, &["rev-parse", "HEAD"]);
        data["revision"] = base.clone().into();
        fs::remove_file(root.join(extra)).unwrap();
        assert_eq!(
            accepted(invoke(
                root,
                &["verify-terraform-provider-lock", "mirror", &base],
                &data
            )),
            case["expected"]
        );
        branch_held(root, &data, &base, BRANCH_HOLD);
    }
}

#[test]
fn mirror_branch_rejects_wrong_original_pair_platform_evidence_and_override_manifest() {
    let document = fixture();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut data = document["cases"][0]["payload"].clone();
    let base = init(root, &mut data, "sha256");
    let mut other = document["cases"][2]["payload"].clone();
    other["revision"] = base.clone().into();
    accepted(invoke(
        root,
        &["verify-terraform-provider-lock", "mirror", &base],
        &other,
    ));
    branch_held(root, &other, &base, BRANCH_HOLD);
    let mut missing = data.clone();
    missing["trusted"].as_array_mut().unwrap().pop();
    branch_held(root, &missing, &base, BAD);
    write(root, "README.md", "new HEAD\n");
    git(root, &["add", "README.md"]);
    git(root, &["commit", "-qm", "moved"]);
    branch_held(root, &data, &base, BRANCH_HOLD);

    let override_dir = tempfile::tempdir().unwrap();
    let root = override_dir.path();
    let mut data = document["cases"][0]["payload"].clone();
    let source = data["files"]
        .as_object_mut()
        .unwrap()
        .remove("main.tf")
        .unwrap();
    data["files"]["local_override.tf"] = source;
    data["group"]["updates"][0]["dep"]["file"] = "local_override.tf".into();
    let base = init(root, &mut data, "sha1");
    // A literal standalone provider snapshot is observable, but this
    // complete explicit local branch profile does not admit override files.
    accepted(invoke(
        root,
        &["verify-terraform-provider-lock", "mirror", &base],
        &data,
    ));
    branch_held(root, &data, &base, BRANCH_HOLD);
}

#[cfg(unix)]
#[test]
fn mirror_branch_rejects_nonregular_tracked_entries_even_when_omitted() {
    let document = fixture();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut data = document["cases"][0]["payload"].clone();
    init(root, &mut data, "sha1");
    std::os::unix::fs::symlink("README.md", root.join("link")).unwrap();
    git(root, &["add", "link"]);
    git(root, &["commit", "-qm", "hidden"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    data["revision"] = base.clone().into();
    fs::remove_file(root.join("link")).unwrap();
    branch_held(root, &data, &base, BRANCH_HOLD);
}
