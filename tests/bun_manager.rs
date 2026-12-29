//! Manager identity is selected by the supervisor, independently per directory.
use renovo::{
    protocol::{Native, audit},
    providers,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::Write,
    process::{Command, Stdio},
};

fn run(args: &[&str], input: &Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(input).unwrap())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    serde_json::from_slice(&out.stdout).unwrap()
}

const BODY: &str = r#"{"dependencies":{"demo":"1.0.0"},"devDependencies":{"widget":"1.0.0"}}"#;
const CONFIG: &str = r#"{
    "packageRules":[
      {"matchManagers":["npm"],"groupName":"node"},
      {"matchManagers":["bun"],"matchDatasources":["npm"],"groupName":"bun"},
      {"matchManagers":["bun"],"matchDepTypes":["devDependencies"],"groupName":"tools"}
    ]
}"#;

#[test]
fn sibling_only_selects_bun_and_preserves_the_npm_datasource() {
    for lock in ["bun.lock", "bun.lockb"] {
        let files = BTreeMap::from([
            ("package.json".to_owned(), BODY.to_owned()),
            (lock.to_owned(), String::new()),
            ("app/package.json".to_owned(), BODY.to_owned()),
            ("app/yarn.lock".to_owned(), String::new()),
            ("tool/package.json".to_owned(), BODY.to_owned()),
            (format!("tool/{lock}"), String::new()),
        ]);
        let deps = run(
            &["extract"],
            &json!({"files":files,"config":"{}","releases":{}}),
        );
        assert_eq!(deps.as_array().unwrap().len(), 6);
        for dep in deps.as_array().unwrap() {
            let expected = if dep["file"] == "app/package.json" {
                "npm"
            } else {
                "bun"
            };
            assert_eq!(dep["manager"], expected);
            assert_eq!(dep["datasource"], "npm");
        }
        assert_eq!(
            providers::extract("package.json", BODY).unwrap()[0].manager,
            "npm"
        );
        assert_eq!(
            providers::extract_in_snapshot("package.json", &files).unwrap()[0].manager,
            "bun"
        );
    }
}

#[test]
fn rules_partition_managers_and_sections_with_independent_jobs() {
    let input = json!({"files":{"app/package.json":BODY,"package.json":BODY,"app/bun.lock":""},
        "config":CONFIG,"releases":{"npm:demo":["1.1.0"],"npm:widget":["1.1.0"]}});
    let plan = run(&["plan"], &input);
    let groups = plan["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 3);
    for (name, manager, count) in [("node", "npm", 2), ("bun", "bun", 1), ("tools", "bun", 1)] {
        let group = groups.iter().find(|g| g["name"] == name).unwrap();
        let jobs = group["jobs"].as_array().unwrap();
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0]["manager"], manager);
        assert_eq!(jobs[0]["updates"].as_array().unwrap().len(), count);
    }
    let edited = run(&["patch", "tools"], &input);
    assert_eq!(
        edited,
        json!({"app/package.json":BODY.replace("\"widget\":\"1.0.0\"","\"widget\":\"1.1.0\"")})
    );
}

#[test]
fn bun_options_do_not_leak_into_npm_or_the_single_file_wire_protocol() {
    let body = r#"{"dependencies":{"demo":"^1.0.0"}}"#;
    let files = BTreeMap::from([
        ("package.json".to_owned(), body.to_owned()),
        ("bun.lock".to_owned(), String::new()),
        ("app/package.json".to_owned(), body.to_owned()),
    ]);
    let releases = BTreeMap::from([("npm:demo".to_owned(), vec!["1.1.0".to_owned()])]);
    let config =
        r#"{"groupName":"weekly","bun":{"rangeStrategy":"auto"},"npm":{"rangeStrategy":"bump"}}"#;
    let patch = run(
        &["patch", "weekly"],
        &json!({"files":files,"config":config,"releases":releases}),
    );
    assert_eq!(
        patch,
        json!({"app/package.json":body.replace("1.0.0","1.1.0")})
    );
    let report = audit::compare(
        &Native,
        audit::Snapshot {
            files: &files,
            config: r#"{"enabledManagers":["bun"]}"#,
            presets: &BTreeMap::new(),
            releases: &releases,
            time: None,
            sources: None,
        },
    )
    .unwrap();
    assert_eq!((report.dependencies, report.edits), (2, 1));
}
