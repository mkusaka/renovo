use renovo::planner::operations::commit_table::{Request, preview};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn request(config: &str, manifest: &str, members: &[(&str, &str, &str, &str, &str)]) -> Value {
    let base = "a".repeat(40);
    let hash = |text: &str| format!("{:x}", Sha256::digest(text.as_bytes()));
    let updates: Vec<_> = members.iter().map(|&(name,current,next,_,_)|
        json!({"dep":{"file":"package.json","manager":"npm","datasource":"npm","name":name,"current":current},"next":next})).collect();
    let observed: Vec<_> = updates.iter().zip(members).rev().map(|(update,&(_,_,_,from,to))|
        json!({"update":update,"current_version":from,"new_version":to})).collect();
    json!({"schema":1,"base":base,"profile":{"base":base,"config":config,"config_sha256":hash(config),
        "manifest":manifest,"manifest_sha256":hash(manifest)},"group":{"name":"sample","updates":updates},
        "observed":{"base":base,"group":"sample","members":observed}})
}

fn run(input: &Value) -> Result<Value, String> {
    let request: Request = serde_json::from_value(input.clone()).map_err(|_| "invalid request")?;
    serde_json::to_value(preview(request)?).map_err(|_| "invalid report".into())
}

#[test]
fn table_uses_resolved_versions_not_manifest_lower_bounds_and_local_rule_order()
-> Result<(), String> {
    let config = r#"{extends:['config:best-practices'],commitBodyTable:false,
      packageRules:[
        {matchDepNames:['friendly'],matchDepTypes:['devDependencies'],commitBodyTable:true},
        {matchUpdateTypes:['patch'],commitBodyTable:false}
      ]}"#;
    let manifest = r#"{"devDependencies":{"friendly":"npm:remote@^1.0.0","another":"1.0.0"}}"#;
    let input = request(
        config,
        manifest,
        &[
            ("remote", "^1.0.0", "^1.1.0", "1.0.5", "1.1.0"),
            ("another", "1.0.0", "1.0.1", "1.0.0", "1.0.1"),
        ],
    );
    let report = run(&input)?;
    assert_eq!(
        report,
        json!({"schema":1,"full_config_supported":false,"expected_base":"a".repeat(40),
        "rows":1,"table":"| datasource | package | from  | to    |\n| ---------- | ------- | ----- | ----- |\n| npm        | remote  | 1.0.5 | 1.1.0 |\n"})
    );
    let hidden = request(
        "{extends:['config:best-practices']}",
        manifest,
        &[("remote", "^1.0.0", "^1.1.0", "1.0.5", "1.1.0")],
    );
    assert_eq!(run(&hidden)?["table"], Value::Null);
    Ok(())
}

#[test]
fn rows_sort_by_local_name_and_dedupe_identical_registry_versions() -> Result<(), String> {
    const CONFIG: &str = "{extends:['config:best-practices'],commitBodyTable:true}";
    let input = request(
        CONFIG,
        r#"{"dependencies":{"zz":"npm:alpha@1.0.0","aa":"npm:zeta@^1.0.0","bb":"npm:zeta@~1.0.0"}}"#,
        &[
            ("alpha", "1.0.0", "1.0.1", "1.0.0", "1.0.1"),
            ("zeta", "~1.0.0", "~1.0.1", "1.0.0", "1.0.1"),
            ("zeta", "^1.0.0", "^1.0.1", "1.0.0", "1.0.1"),
        ],
    );
    let report = run(&input)?;
    assert_eq!(report["rows"], 2);
    assert_eq!(
        report["table"],
        "| datasource | package | from  | to    |\n| ---------- | ------- | ----- | ----- |\n| npm        | zeta    | 1.0.0 | 1.0.1 |\n| npm        | alpha   | 1.0.0 | 1.0.1 |\n"
    );

    let typed = request(
        CONFIG,
        r#"{"dependencies":{"@types/foo":"1.0.0","foo":"1.0.0"}}"#,
        &[
            ("@types/foo", "1.0.0", "1.0.1", "1.0.0", "1.0.1"),
            ("foo", "1.0.0", "1.0.1", "1.0.0", "1.0.1"),
        ],
    );
    let report = run(&typed)?;
    let table = report["table"].as_str().unwrap();
    assert!(table.find("| foo ").unwrap() < table.find("| @types/foo ").unwrap());
    Ok(())
}

#[test]
fn preview_requires_exact_observation_and_rejects_unsafe_or_unsupported_fields()
-> Result<(), String> {
    const CONFIG: &str = "{extends:['config:best-practices'],commitBodyTable:true}";
    const MANIFEST: &str = r#"{"dependencies":{"widget":"^1.0.0"}}"#;
    let input = request(
        CONFIG,
        MANIFEST,
        &[("widget", "^1.0.0", "^1.1.0", "1.0.5", "1.1.0")],
    );
    assert_eq!(run(&input)?["rows"], 1);
    for (section, key, bad) in [
        ("profile", "base", json!("b".repeat(40))),
        ("profile", "config_sha256", json!("0".repeat(64))),
        ("profile", "manifest_sha256", json!("0".repeat(64))),
        ("observed", "base", json!("b".repeat(40))),
        ("observed", "group", json!("other")),
        ("group", "name", json!("unsafe\nline")),
    ] {
        let mut copy = input.clone();
        copy[section][key] = bad;
        assert!(run(&copy).is_err());
    }
    for bad in [
        "0.9.0",
        "2.0.0",
        "1.0.5+metadata",
        "1.0.5-rc.1",
        "1.0.5|inject",
        "v1.0.5",
        "1.0.5\n",
    ] {
        let mut copy = input.clone();
        copy["observed"]["members"][0]["current_version"] = json!(bad);
        assert!(run(&copy).is_err());
    }
    for bad in ["1.0.6", "1.1.0\n", "1.1.0+meta", "1.1.0|x", "2.0.0"] {
        let mut copy = input.clone();
        copy["observed"]["members"][0]["new_version"] = json!(bad);
        assert!(run(&copy).is_err());
    }
    for field in ["name", "current", "file", "manager", "datasource"] {
        let mut copy = input.clone();
        copy["observed"]["members"][0]["update"]["dep"][field] = json!("different");
        assert!(run(&copy).is_err());
    }
    let mut copy = input.clone();
    copy["observed"]["members"] = json!([]);
    assert!(run(&copy).is_err());
    let mut copy = input.clone();
    let repeated_update = copy["group"]["updates"][0].clone();
    let repeated_observation = copy["observed"]["members"][0].clone();
    copy["group"]["updates"]
        .as_array_mut()
        .unwrap()
        .push(repeated_update);
    copy["observed"]["members"]
        .as_array_mut()
        .unwrap()
        .push(repeated_observation);
    assert!(run(&copy).is_err());
    let mut copy = input.clone();
    copy["group"]["updates"][0]["dep"]["extra"] = json!(true);
    assert!(run(&copy).is_err());
    let same_local_name = request(
        CONFIG,
        r#"{"dependencies":{"widget":"^1.0.0"},"devDependencies":{"widget":"~1.0.0"}}"#,
        &[
            ("widget", "^1.0.0", "^1.1.0", "1.0.5", "1.1.0"),
            ("widget", "~1.0.0", "~1.1.0", "1.0.5", "1.1.0"),
        ],
    );
    assert!(run(&same_local_name).is_err());
    for (manifest, name) in [
        (
            r#"{"dependencies":{"widget":"^1.0.0","another":"npm:widget@^1.0.0"}}"#,
            "widget",
        ),
        (
            r#"{"dependencies":{"widget":"^1.0.0"},"workspaces":["packages/*"]}"#,
            "widget",
        ),
        (
            r#"{"dependencies":{"danger|pipe":"^1.0.0"}}"#,
            "danger|pipe",
        ),
    ] {
        let bad = request(
            CONFIG,
            manifest,
            &[(name, "^1.0.0", "^1.1.0", "1.0.5", "1.1.0")],
        );
        assert!(run(&bad).is_err());
    }
    for config in [
        "{extends:['config:best-practices'],commitBodyTable:'true'}",
        "{extends:['config:best-practices'],commitBodyTable:true,commitBodyTable:false}",
        "{extends:['config:best-practices'],commitBody:'user supplied template'}",
        "{extends:['config:best-practices'],versioning:'loose',commitBodyTable:true}",
        "{extends:['config:best-practices'],packageRules:[{matchSourceUrls:['https://example.invalid/project'],commitBodyTable:true}]}",
    ] {
        assert!(
            run(&request(
                config,
                MANIFEST,
                &[("widget", "^1.0.0", "^1.1.0", "1.0.5", "1.1.0")]
            ))
            .is_err()
        );
    }
    Ok(())
}

#[test]
fn actual_cli_preview_matches_native_report_without_external_effects()
-> Result<(), Box<dyn std::error::Error>> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let input = request(
        "{extends:['config:best-practices'],commitBodyTable:true}",
        r#"{"dependencies":{"widget":"1.0.0"}}"#,
        &[("widget", "1.0.0", "1.0.1", "1.0.0", "1.0.1")],
    );
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg("preview-best-practices-commit-table")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())?;
    let output = child.wait_with_output()?;
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout)?,
        run(&input)?
    );
    Ok(())
}
