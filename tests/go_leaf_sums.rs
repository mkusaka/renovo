//! The independent fixed Go SDK fixture defines exact h1 history-retaining updates.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};
const BASE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BAD: &[u8] = b"renovo: invalid or unsupported Go leaf checksum transaction\n";

fn fixture() -> Value {
    serde_json::from_str(include_str!("support/go_leaf_sums.json")).unwrap()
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
    invoke(root, &["verify-go-leaf-sums", "go-leaf", BASE], input)
}

fn held(root: &Path, input: &Value) {
    let output = verify(root, input);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stderr, BAD);
    assert!(output.stdout.is_empty());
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
fn all_reviewed_direct_leaf_sums_and_existing_history_are_preserved() {
    let dir = tempfile::tempdir().unwrap();
    for case in fixture()["cases"].as_array().unwrap() {
        let input = &case["payload"];
        let expected = &case["expected"];
        let file = case["manifest"].as_str().unwrap();
        let sum_file = case["lock"].as_str().unwrap();
        let patch = accepted(verify(dir.path(), input));
        assert_eq!(&patch, expected, "{}", case["name"]);
        let coverage = accepted(invoke(
            dir.path(),
            &["inspect-go-sums"],
            &json!({"schema":1,"manifest":patch[file],"lock":patch[sum_file]}),
        ));
        assert_eq!(coverage["complete"], true);
        let mut releases = serde_json::Map::new();
        for receipt in input["trusted"].as_array().unwrap() {
            let name = format!("go:{}", receipt["module"].as_str().unwrap());
            let version = receipt["version"].as_str().unwrap();
            let options = releases.entry(name).or_insert_with(|| json!([]));
            options.as_array_mut().unwrap().push(version.into());
        }
        let snapshot =
            json!({"files":input["files"],"config":"{groupName:'go-leaf'}","releases":releases});
        let plan = accepted(invoke(dir.path(), &["plan"], &snapshot));
        assert_eq!(plan["groups"].as_array().unwrap().len(), 1);
        let ordinary = invoke(dir.path(), &["patch", "go-leaf"], &snapshot);
        assert_eq!(ordinary.status.code(), Some(1));
        assert_eq!(
            ordinary.stderr,
            b"renovo: Go module artifact verification required\n"
        );
        let mut updated = snapshot;
        updated["files"] = patch.clone();
        assert_eq!(
            accepted(invoke(dir.path(), &["plan"], &updated))["groups"],
            json!([])
        );
        let mut stale = input.clone();
        stale["files"] = patch;
        held(dir.path(), &stale);
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn receipt_binding_and_unsupported_module_shapes_fail_closed() {
    let dir = tempfile::tempdir().unwrap();
    let document = fixture();
    let original = &document["cases"][0]["payload"];
    for case in 0..16 {
        let mut data = original.clone();
        match case {
            0 => data["trusted"][0]["leaf"] = false.into(),
            1 => data["trusted"][0]["zip_sum"] = data["trusted"][1]["zip_sum"].clone(),
            2 => data["trusted"][2]["mod_sum"] = data["trusted"][0]["mod_sum"].clone(),
            3 => data["trusted"][2]["files_base64"]["leaf.go"] = "!".into(),
            4 => data["trusted"][2]["files_base64"]["../outside"] = "YQ==".into(),
            5 => {
                data["trusted"].as_array_mut().unwrap().pop();
            }
            6 => {
                let duplicate = data["trusted"][0].clone();
                data["trusted"].as_array_mut().unwrap().push(duplicate);
            }
            7 => data["trusted"][2]["unexpected"] = true.into(),
            8 => data["group"]["updates"][0]["dep"]["datasource"] = "npm".into(),
            9 => data["revision"] = "b".repeat(40).into(),
            10 => data["files"]["go.work"] = "go 1.24.0\n".into(),
            11 => {
                data["files"]["go.mod"] = (data["files"]["go.mod"].as_str().unwrap().to_owned()
                    + "\nreplace example.invalid/leaf => ../leaf\n")
                    .into()
            }
            12 => {
                data["files"]["go.mod"] = data["files"]["go.mod"]
                    .as_str()
                    .unwrap()
                    .replace(
                        "example.invalid/leaf v1.0.0",
                        "example.invalid/leaf v1.0.0 // indirect",
                    )
                    .into()
            }
            13 => {
                let sum = data["files"]["go.sum"].as_str().unwrap();
                data["files"]["go.sum"] =
                    (sum.to_owned() + sum.lines().next().unwrap() + "\n").into();
            }
            14 => {
                let sum = data["files"]["go.sum"].as_str().unwrap();
                data["files"]["go.sum"] = sum.lines().skip(1).collect::<Vec<_>>().join("\n").into();
            }
            _ => data["group"]["updates"][0]["next"] = "v2.0.0".into(),
        }
        held(dir.path(), &data);
    }
    for recomputed in document["bad_evidence"].as_array().unwrap() {
        let mut data = original.clone();
        data["trusted"][2] = recomputed.clone();
        held(dir.path(), &data);
    }
    // An already recorded target digest may be reused only if it agrees.
    let mut conflict = document["cases"][2]["payload"].clone();
    let exact = conflict["trusted"][2]["zip_sum"].as_str().unwrap();
    conflict["files"]["go.sum"] = conflict["files"]["go.sum"]
        .as_str()
        .unwrap()
        .replace(exact, conflict["trusted"][0]["zip_sum"].as_str().unwrap())
        .into();
    held(dir.path(), &conflict);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}
