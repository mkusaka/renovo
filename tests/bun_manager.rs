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

#[path = "support/provider_fixture.rs"]
mod provider_fixture;

#[test]
fn runtime_and_npm_bun_dependency_share_a_release_and_keep_their_managers() -> Result<(), String> {
    provider_fixture::verify(
        include_str!("../fixtures/bun-runtime-profile.json"),
        "bun-toolchain",
        3,
        2,
    )
}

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

#[test]
fn exact_bun_age_groups_are_scoped_to_npm_metadata() {
    let config = "{groupName:'node',packageRules:[{matchManagers:['bun'],groupName:'recent'},{matchManagers:['bun'],matchCurrentAge:'>= 1 day',groupName:'old'}]}";
    let input = json!({"files":{"app/package.json":BODY,"package.json":BODY,"app/bun.lock":""},
    "config":config,"releases":{"npm:demo":["1.1.0"],"npm:widget":["1.1.0"]},
    "time":{"now":100000,"published":{
        "npm:demo":{"1.0.0":13600},"npm:widget":{"1.0.0":13601},"bun:widget":{"1.0.0":1}
    }}});
    let plan = run(&["plan"], &input);
    let groups = plan["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 3);
    let node = groups.iter().find(|g| g["name"] == "node").unwrap();
    assert_eq!(node["jobs"][0]["manager"], "npm");
    assert_eq!(node["jobs"][0]["updates"].as_array().unwrap().len(), 2);
    for (label, name) in [("old", "demo"), ("recent", "widget")] {
        let patch = run(&["patch", label], &input);
        let expected = BODY.replace(
            &format!(r#""{name}":"1.0.0""#),
            &format!(r#""{name}":"1.1.0""#),
        );
        assert_eq!(patch, json!({"app/package.json":expected}));
    }
}

#[test]
fn bun_ranges_cannot_substitute_the_declared_floor_for_the_locked_version() {
    use renovo::planner::{TimeContext, plan_with_files};
    let files = BTreeMap::from([
        (
            "package.json".to_owned(),
            r#"{"dependencies":{"demo":"^1.0.0"}}"#.to_owned(),
        ),
        ("bun.lock".to_owned(), String::new()),
    ]);
    let deps = providers::extract_in_snapshot("package.json", &files).unwrap();
    let time = TimeContext {
        now: 100000,
        published: BTreeMap::from([("npm:demo".into(), BTreeMap::from([("1.0.0".into(), 1)]))]),
    };
    assert!(
        plan_with_files(
            &["{packageRules:[{matchCurrentAge:'>= 1 day',groupName:'old'}]}"],
            &BTreeMap::new(),
            &deps,
            &BTreeMap::from([("npm:demo".into(), vec!["2.0.0".into()])]),
            Some(&time),
            None,
            Some(&files),
        )
        .is_err()
    );
}
