//! A custom extraction does not turn a solver artifact into an editable manifest.
use renovo::{custom::CustomManagers, planner, publish};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::Write,
    process::{Command, Output, Stdio},
};

const SOURCE: &str = "widget=1.0.0\n";

fn config(file: &str) -> String {
    json!({
        "customManagers":[{
            "customType":"regex", "managerFilePatterns":[file],
            "matchStrings":["widget=(?<currentValue>[0-9.]+)"],
            "depNameTemplate":"fixture", "datasourceTemplate":"npm"
        }],
        "packageRules":[{"matchManagers":["custom.regex"],"groupName":"reviewed"}]
    })
    .to_string()
}

fn invoke(args: &[&str], request: &Value) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_renovo"));
    command
        .args(args)
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(request).unwrap())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn fixture(file: &str, content: &str, held: bool) {
    let config = config(file);
    let manager = CustomManagers::parse(&config).unwrap();
    let dependencies = manager.extract(file, content).unwrap();
    assert_eq!(dependencies.len(), 1);
    let releases = BTreeMap::from([("npm:fixture".into(), vec!["1.1.0".into()])]);
    let groups = planner::plan(&config, &dependencies, &releases).unwrap();
    let files = BTreeMap::from([(file.into(), content.into())]);
    let report = publish::check_plan(&groups[0], &files, &manager);
    let patch = publish::reconstruct_with(&groups[0], &files, &manager);
    let request = json!({"files":files,"config":config,"releases":releases});
    let plan = invoke(&["plan"], &request);
    let actual_patch = invoke(&["patch", "reviewed"], &request);
    if held {
        assert!(report.is_err() && patch.is_err(), "{file}");
        for output in [plan, actual_patch] {
            assert!(
                !output.status.success() && output.stdout.is_empty(),
                "{file}"
            );
        }
    } else {
        let expected = content.replace("1.0.0", "1.1.0");
        assert_eq!(report.unwrap(), [file]);
        assert_eq!(patch.unwrap()[file], expected);
        assert!(plan.status.success() && plan.stderr.is_empty());
        assert!(actual_patch.status.success() && actual_patch.stderr.is_empty());
        assert_eq!(
            serde_json::from_slice::<Value>(&actual_patch.stdout).unwrap(),
            json!({(file):expected})
        );
    }
}

#[test]
fn recognized_lock_artifacts_never_enter_the_ordinary_edit_path() {
    for file in [
        "package-lock.json",
        "web/NPM-SHRINKWRAP.JSON",
        "pnpm-lock.yaml",
        "site/yarn.lock",
        "bun.lock",
        "bun.lockb",
        "app/Cargo.lock",
        "Gemfile.lock",
        "gems.locked",
        "Pipfile.lock",
        "poetry.lock",
        "uv.lock",
        "composer.lock",
    ] {
        fixture(file, SOURCE, true);
    }
    fixture("tools/catalog.txt", SOURCE, false);
}

#[test]
fn custom_hashed_requirements_preserve_hash_binding_but_unhashed_input_works() {
    for file in [
        "requirements.txt",
        "nested/REQUIREMENTS.txt",
        "constraints-dev.txt",
    ] {
        fixture(file, "widget=1.0.0\n# --hash=sha256:fixture\n", true);
    }
    fixture("requirements.txt", SOURCE, false);
}
