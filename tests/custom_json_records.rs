//! Direct JSONata selectors use the existing span-checked custom manager.
use renovo::{Update, custom::CustomManagers, planner, publish};
use serde_json::json;
use std::collections::BTreeMap;

const FILE: &str = "tools.json";

fn config(selector: &str, mut options: serde_json::Value) -> String {
    options["customType"] = json!("jsonata");
    options["fileFormat"] = json!("json");
    options["managerFilePatterns"] = json!([FILE]);
    options["matchStrings"] = json!([selector]);
    json!({
        "customManagers":[options],
        "packageRules":[{"matchManagers":["custom.jsonata"],"groupName":"catalog"}]
    })
    .to_string()
}

#[test]
fn nested_records_keep_order_and_only_the_selected_spans_change() -> Result<(), String> {
    let source = r#"{"note":"é 1.0.0","tools":[{"pins":[
        {"packageName":"beta","datasource":"npm","currentValue":"1.0.0"}
    ]},{},{"pins":[
        {"depName":"alpha","datasource":"npm","currentValue":"1.0.0"}
    ]}]}"#;
    for selector in ["$.tools.pins", "tools.pins"] {
        let config = config(selector, json!({}));
        let manager = CustomManagers::parse(&config)?;
        let deps = manager.extract(FILE, source)?;
        assert_eq!(
            deps.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(),
            ["beta", "alpha"]
        );
        assert!(deps.iter().all(|d| d.manager == "custom.jsonata"));
        let releases = BTreeMap::from([
            ("npm:alpha".into(), vec!["1.1.0".into()]),
            ("npm:beta".into(), vec!["1.2.0".into()]),
        ]);
        let plan = planner::plan(&config, &deps, &releases)?;
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0].name, "catalog");
        let files = BTreeMap::from([(FILE.into(), source.into())]);
        let changed = publish::reconstruct_with(&plan[0], &files, &manager)?;
        assert_eq!(
            changed[FILE],
            source
                .replacen("\"1.0.0\"", "\"1.2.0\"", 1)
                .replacen("\"1.0.0\"", "\"1.1.0\"", 1)
        );
        assert!(
            planner::plan(&config, &manager.extract(FILE, &changed[FILE])?, &releases)?.is_empty()
        );
        assert!(manager.extract(FILE, "{}")?.is_empty());
    }
    Ok(())
}

#[test]
fn root_record_and_array_accept_only_omitted_literal_metadata() -> Result<(), String> {
    for name in ["depNameTemplate", "packageNameTemplate"] {
        let cfg = config("$", json!({(name):"tool","datasourceTemplate":"npm"}));
        let manager = CustomManagers::parse(&cfg)?;
        for source in [
            r#"{"currentValue":"v1.0.0"}"#,
            r#"[{"currentValue":"v1.0.0"}]"#,
        ] {
            let deps = manager.extract(FILE, source)?;
            assert_eq!(deps.len(), 1);
            assert_eq!(deps[0].name, "tool");
            let update = Update {
                dep: deps[0].clone(),
                next: "v1.2.0".into(),
            };
            assert_eq!(
                manager.edit(source, &update)?,
                source.replace("v1.0.0", "v1.2.0")
            );
        }
        for field in ["depName", "packageName", "datasource"] {
            let source = json!({(field):"tool","currentValue":"1.0.0"});
            assert!(manager.extract(FILE, &source.to_string()).is_err());
        }
    }
    Ok(())
}

#[test]
fn mixed_arrays_fail_together_on_unmodeled_fields_or_unwritable_pins() -> Result<(), String> {
    let manager = CustomManagers::parse(&config("$", json!({})))?;
    let valid = json!({"depName":"one","datasource":"npm","currentValue":"1.0.0"});
    for field in [
        "packageName",
        "registryUrl",
        "credentials",
        "versioning",
        "currentDigest",
        "extra",
    ] {
        let mut invalid = valid.clone();
        invalid[field] = json!("unsupported");
        assert!(
            manager
                .extract(FILE, &json!([valid, invalid]).to_string())
                .is_err()
        );
    }
    for row in [
        r#"{"depName":"one","datasource":"npm","currentValue":"\u0031.0.0"}"#,
        r#"{"depName":"one","datasource":"npm","currentValue":"1.0.0","currentValue":"2.0.0"}"#,
        r#"{"depName":"one","datasource":"npm","currentValue":1}"#,
        r#"{"depName":"one","datasource":"https://example.invalid","currentValue":"1.0.0"}"#,
        r#"{"depName":"one","currentValue":"1.0.0"}"#,
        r#"{"datasource":"npm","currentValue":"1.0.0"}"#,
        "null",
        "{}",
        "[]",
    ] {
        assert!(manager.extract(FILE, &format!("[{valid},{row}]")).is_err());
    }
    assert!(manager.extract(FILE, "[]")?.is_empty());
    let oversized = serde_json::to_string(&vec![valid; 4097]).map_err(|_| "fixture")?;
    assert!(manager.extract(FILE, &oversized).is_err());
    Ok(())
}

#[test]
fn quoted_paths_select_literal_keys_and_only_their_version_bytes() -> Result<(), String> {
    let selector = r#"$.`@team/tools`.`v.1`.{
        "depName": `package-name`, "currentValue": pin.`release version`, "datasource": "npm"
    }"#;
    let manager = CustomManagers::parse(&config(selector, json!({})))?;
    let source = r#"{"@team/tools":{
        "v":{"1":"1.0.0"},
        "v.1":{"package-name":"demo","pin":{"release version":"1.0.0","note":"1.0.0"}}
    }}"#;
    let mut deps = manager.extract(FILE, source)?;
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].name, "demo");
    let update = Update {
        dep: deps.remove(0),
        next: "1.2.0".into(),
    };
    let edited = manager.edit(source, &update)?;
    let expected = source.replace("version\":\"1.0.0", "version\":\"1.2.0");
    assert_eq!(edited, expected);
    assert_eq!(manager.extract(FILE, &edited)?[0].current, "1.2.0");
    Ok(())
}

#[test]
fn terminal_filters_keep_excluded_rows_out_of_edits() -> Result<(), String> {
    let source = r#"{"tools":[
        {"depName":"a","datasource":"npm","currentValue":"1.0.0"},
        {"depName":"a","datasource":"crate","currentValue":"1.0.0"},
        {"depName":"b","datasource":"NPM","currentValue":"1.0.0"},
        {"other":true}
    ]}"#;
    for selector in [
        "tools[datasource='npm']",
        r#"$.tools[ datasource = "npm" ]"#,
    ] {
        let manager = CustomManagers::parse(&config(selector, json!({})))?;
        let mut deps = manager.extract(FILE, source)?;
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].datasource, "npm");
        let update = Update {
            dep: deps.remove(0),
            next: "1.1.0".into(),
        };
        let edited = manager.edit(source, &update)?;
        assert_eq!(edited, source.replacen("1.0.0", "1.1.0", 1));
        for invalid in [
            r#"{"datasource":["npm"]}"#,
            r#"{"datasource":"npm","currentValue":"1.0.0"}"#,
            r#"{"datasource":"npm","datasource":"crate"}"#,
        ] {
            let bad = source.replace(r#"{"other":true}"#, invalid);
            assert!(manager.extract(FILE, &bad).is_err());
            assert!(manager.edit(&bad, &update).is_err());
        }
    }
    Ok(())
}

#[test]
fn filter_precedes_projection_without_copying_rows() -> Result<(), String> {
    let selector = r#"tools.pins[`tool type`='node'].{
        "depName":name,"currentValue":pin.version,"datasource":"npm"
    }"#;
    let manager = CustomManagers::parse(&config(selector, json!({})))?;
    let source = r#"{"tools":[
        {"pins":[{"tool type":"ruby","pin":{"version":"1.0.0"}}]},
        {"pins":[{"tool type":"node","name":"demo","pin":{"version":"1.0.0"}}]}
    ]}"#;
    let deps = manager.extract(FILE, source)?;
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].name, "demo");
    Ok(())
}

#[test]
fn direct_selector_remains_a_bounded_path() {
    for selector in [
        "",
        "$.",
        "$eval(tools)",
        "tools.*",
        "tools[0][1]",
        "tools[01]",
        "tools[-1]",
        "tools[4096]",
        "tools[currentValue='1.0.0']",
        "tools[a.b='x']",
        "tools[a='x'].pins",
        "tools[a='x'][b='y']",
        "tools[a='x' or b='y']",
        "tools[a=b]",
        "tools[a=true]",
        "tools[a='x]",
        "tools[a='']",
        &format!("tools[a='{}']", "x".repeat(129)),
        r#"tools[pin='1.0.0'].{"depName":name,"datasource":"npm","currentValue":pin}"#,
        "tools..pins",
        "tools.true",
        r#"tools.{"depName":name,"datasource":"npm","currentValue":pin.true}"#,
        "tools.``",
        "tools.`open",
        "tools.`pins`extra",
        "tools.`pins`[0].other",
        "tools.`pins`.`a+b`",
        "tools.`a``b`",
        "tools.`$eval(name)`",
        &format!("tools.`{}`", "x".repeat(129)),
        "tools.",
        "a.b.c.d.e.f.g.h.i.j.k.l.m.n.o.p.q",
        &"x".repeat(129),
    ] {
        assert!(CustomManagers::parse(&config(selector, json!({}))).is_err());
    }
    for options in [
        json!({"depNameTemplate":"a","packageNameTemplate":"b"}),
        json!({"datasourceTemplate":"{{datasource}}"}),
        json!({"depNameTemplate":""}),
    ] {
        assert!(CustomManagers::parse(&config("$", options)).is_err());
    }
}

mod cli {
    use serde_json::{Value, json};
    use std::{
        io::Write,
        process::{Command, Output, Stdio},
    };

    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

    fn run(args: &[&str], snapshot: &Value) -> Result<Output> {
        let mut command = Command::new(env!("CARGO_BIN_EXE_renovo"));
        command.env_clear();
        if let Some(path) = std::env::var_os("LLVM_PROFILE_FILE") {
            command.env("LLVM_PROFILE_FILE", path);
        }
        let mut child = command
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        child
            .stdin
            .take()
            .ok_or("no stdin")?
            .write_all(&serde_json::to_vec(snapshot)?)?;
        Ok(child.wait_with_output()?)
    }

    fn success(args: &[&str], snapshot: &Value) -> Result<Value> {
        let result = run(args, snapshot)?;
        assert!(
            result.status.success() && result.stderr.is_empty(),
            "{args:?}"
        );
        Ok(serde_json::from_slice(&result.stdout)?)
    }

    fn snapshot() -> Value {
        let config = json!({
            "customManagers":[
                {"customType":"jsonata","fileFormat":"json","managerFilePatterns":["api/tools.json","web/tools.json"],"matchStrings":["tools"]},
                {"customType":"regex","managerFilePatterns":["api/widget.txt"],
                 "matchStrings":["(?<depName>[a-z]+)=(?<currentValue>[0-9.]+)"],"datasourceTemplate":"npm"}
            ],
            "packageRules":[{"matchManagers":["custom.jsonata","custom.regex"],"groupName":"catalog"}]
        });
        json!({
            "config":config.to_string(),
            "files":{
                "api/tools.json":r#"{"note":"1.0.0","tools":[{"depName":"alpha","datasource":"npm","currentValue":"1.0.0"}]}"#,
                "api/widget.txt":"beta=1.0.0\n# keep 1.0.0\n"
            },
            "releases":{"npm:alpha":["1.2.0"],"npm:beta":["1.3.0"]}
        })
    }

    #[test]
    fn grouped_patch_and_replay_isolate_by_manager_and_by_workspace() -> Result<()> {
        for (manager, workspace, path, before, after) in [
            (
                "custom.regex",
                "api",
                "api/widget.txt",
                "beta=1.0.0\n# keep 1.0.0\n",
                "beta=1.3.0\n# keep 1.0.0\n",
            ),
            (
                "custom.jsonata",
                "web",
                "web/tools.json",
                r#"{"tools":{"packageName":"beta","datasource":"npm","currentValue":"1.0.0"}}"#,
                r#"{"tools":{"packageName":"beta","datasource":"npm","currentValue":"1.3.0"}}"#,
            ),
        ] {
            let mut input = snapshot();
            input["files"]
                .as_object_mut()
                .ok_or("missing files")?
                .remove("api/widget.txt");
            input["files"][path] = json!(before);
            let mut deps = json!([
                {"file":"api/tools.json","manager":"custom.jsonata","name":"alpha","current":"1.0.0","datasource":"npm"},
                {"file":path,"manager":manager,"name":"beta","current":"1.0.0","datasource":"npm"}
            ]);
            assert_eq!(success(&["extract"], &input)?, deps);
            let report = success(&["plan"], &input)?;
            assert_eq!(report["warnings"], json!([]));
            assert_eq!(
                report["groups"],
                json!([{
                    "name":"catalog","checked_files":["api/tools.json",path],
                    "jobs":[
                        {"manager":"custom.jsonata","workspace":"api","updates":[{"dep":deps[0],"next":"1.2.0"}]},
                        {"manager":manager,"workspace":workspace,"updates":[{"dep":deps[1],"next":"1.3.0"}]}
                    ]
                }])
            );
            let patched = success(&["patch", "catalog"], &input)?;
            assert_eq!(
                patched,
                json!({
                    "api/tools.json":r#"{"note":"1.0.0","tools":[{"depName":"alpha","datasource":"npm","currentValue":"1.2.0"}]}"#,
                    (path):after
                })
            );
            input["files"] = patched;
            deps[0]["current"] = json!("1.2.0");
            deps[1]["current"] = json!("1.3.0");
            assert_eq!(success(&["extract"], &input)?, deps);
            let replay = success(&["plan"], &input)?;
            assert_eq!(replay["dependencies"], 2);
            assert_eq!(replay["groups"], json!([]));
            assert_eq!(replay["warnings"], json!([]));
        }
        Ok(())
    }

    #[test]
    fn missing_releases_or_invalid_records_hold_the_entire_patch() -> Result<()> {
        for missing in ["npm:alpha", "npm:beta"] {
            let mut input = snapshot();
            input["releases"]
                .as_object_mut()
                .ok_or("missing releases")?
                .remove(missing);
            let report = success(&["plan"], &input)?;
            assert_eq!(report["groups"], json!([]));
            assert_eq!(
                report["warnings"],
                json!([format!("{missing}: missing releases")])
            );
            let patch = run(&["patch", "catalog"], &input)?;
            assert!(!patch.status.success() && patch.stdout.is_empty());
            assert_eq!(patch.stderr, b"renovo: incomplete lookup\n");
        }
        let mut input = snapshot();
        input["files"]["api/tools.json"] = json!(
            r#"{"tools":{"depName":"alpha","datasource":"npm","currentValue":"1.0.0","registryUrl":"https://example.invalid"}}"#
        );
        for args in [&["extract"][..], &["plan"], &["patch", "catalog"]] {
            let result = run(args, &input)?;
            assert!(!result.status.success() && result.stdout.is_empty());
            assert_eq!(result.stderr, b"renovo: custom extraction failed\n");
        }
        Ok(())
    }
}

#[test]
fn terminal_inequality_filters_require_present_strings_and_preserve_other_rows()
-> Result<(), String> {
    let source = r#"{"tools":[
        {"depName":"alpha","datasource":"npm","currentValue":"1.0.0"},
        {"depName":"beta","datasource":"crate","currentValue":"1.0.0"},
        {"depName":"gamma","datasource":"NPM","currentValue":"1.0.0"},
        {"other":true}
    ]}"#;
    let manager = CustomManagers::parse(&config("tools[datasource != 'npm']", json!({})))?;
    let deps = manager.extract(FILE, source)?;
    assert_eq!(
        deps.iter().map(|dep| dep.name.as_str()).collect::<Vec<_>>(),
        ["beta", "gamma"]
    );
    let update = Update {
        dep: deps[0].clone(),
        next: "1.1.0".into(),
    };
    let edited = manager.edit(source, &update)?;
    assert_eq!(
        edited,
        source.replace(
            r#""depName":"beta","datasource":"crate","currentValue":"1.0.0""#,
            r#""depName":"beta","datasource":"crate","currentValue":"1.1.0""#,
        )
    );
    assert_eq!(manager.extract(FILE, &edited)?[0].current, "1.1.0");
    let wrong_type = source.replace(r#"{"other":true}"#, r#"{"datasource":null}"#);
    assert!(manager.extract(FILE, &wrong_type).is_err());
    assert!(manager.edit(&wrong_type, &update).is_err());
    assert!(CustomManagers::parse(&config("tools[currentValue!='1.0.0']", json!({}))).is_err());
    Ok(())
}

#[test]
fn inequality_filters_skip_missing_keys_and_match_quoted_keys_literally() -> Result<(), String> {
    let selector =
        r#"tools[`tool.kind`!='skip'].{"depName":name,"currentValue":version,"datasource":"npm"}"#;
    let manager = CustomManagers::parse(&config(selector, json!({})))?;
    let source = r#"{"tools":[
        {"name":"absent","version":"1.0.0","tool":{"kind":"keep"}},
        {"name":"escaped","version":"1.0.0","tool\u002ekind":"keep"},
        {"name":"excluded","version":"1.0.0","tool.kind":"skip"}
    ]}"#;
    let deps = manager.extract(FILE, source)?;
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].name, "escaped");
    Ok(())
}

#[test]
fn malformed_inequality_filters_fail_configuration() {
    for selector in [
        "tools[a ! ='x']",
        "tools[a!=='x']",
        "tools[a!!='x']",
        "tools[a!=]",
        "tools[a!=b]",
        "tools[`a\\u002eb`!='x']",
        "tools[a!='x\\u002ey']",
    ] {
        assert!(
            CustomManagers::parse(&config(selector, json!({}))).is_err(),
            "{selector}"
        );
    }
}

#[test]
fn terminal_inequality_distinguishes_empty_strings_from_missing_fields() -> Result<(), String> {
    let projection =
        r#"tools[kind!='npm'].{"depName":name,"currentValue":version,"datasource":"npm"}"#;
    let manager = CustomManagers::parse(&config(projection, json!({})))?;
    let source = r#"{"tools":[
        {"name":"missing","version":"1.0.0"},
        {"name":"empty","kind":"","version":"1.0.0"},
        {"name":"equal","kind":"npm","version":"1.0.0"}
    ]}"#;
    let deps = manager.extract(FILE, source)?;
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].name, "empty");
    assert_eq!(deps[0].datasource, "npm");
    for selector in [
        "tools[*!='npm']",
        "tools[`*`!='npm']",
        r#"tools[pin!='1.0.0'].{"depName":name,"currentValue":pin.version,"datasource":"npm"}"#,
    ] {
        assert!(
            CustomManagers::parse(&config(selector, json!({}))).is_err(),
            "{selector}"
        );
    }
    Ok(())
}

#[test]
fn terminal_index_source_cases_keep_exact_position_and_fresh_plan() -> Result<(), String> {
    fixed_projection_source_cases(
        include_str!("../fixtures/custom-jsonata-index.reference.json"),
        9,
    )
}

#[test]
fn jsonc_source_cases_keep_comments_and_exact_spans() -> Result<(), String> {
    fixed_projection_source_cases(
        include_str!("../fixtures/custom-jsonata-jsonc.reference.json"),
        6,
    )
}

fn fixed_projection_source_cases(raw: &str, count: usize) -> Result<(), String> {
    let fixture: serde_json::Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let inputs = fixture["inputs"]
        .as_array()
        .ok_or("missing fixture inputs")?;
    let observations = fixture["source"]["rows"].as_array().ok_or("missing rows")?;
    assert_eq!(inputs.len(), count);
    assert_eq!(observations.len(), count);
    for (input, observation) in inputs.iter().zip(observations) {
        assert_eq!(input["label"], observation["label"]);
        let cfg = json!({"customManagers":[input["manager"]],"enabledManagers":["custom.jsonata"]})
            .to_string();
        let manager = CustomManagers::parse(&cfg)?;
        let content = input["content"].as_str().ok_or("missing content")?;
        let file = input["file"].as_str().ok_or("missing file")?;
        let deps = manager.extract(file, content);
        match input["category"].as_str() {
            Some("held") => assert!(deps.is_err()),
            Some("empty") => assert!(deps?.is_empty()),
            Some("ordinary") => {
                let deps = deps?;
                assert_eq!(deps.len(), 1);
                let dep = &deps[0];
                assert_eq!(
                    dep.name,
                    observation["first"]["name"]
                        .as_str()
                        .ok_or("missing name")?
                );
                assert_eq!(
                    dep.current,
                    observation["first"]["current"]
                        .as_str()
                        .ok_or("missing current")?
                );
                assert_eq!(dep.datasource, "npm");
                let current = input["current"].as_str().ok_or("missing current")?;
                let target = input["target"].as_str().ok_or("missing target")?;
                let releases = BTreeMap::from([(
                    format!("npm:{}", dep.name),
                    if current == target {
                        vec![current.to_owned()]
                    } else {
                        vec![current.to_owned(), target.to_owned()]
                    },
                )]);
                let plans = planner::plan(&cfg, &deps, &releases)?;
                let after = observation["after"].as_str().ok_or("missing after")?;
                if current == target {
                    assert!(plans.is_empty());
                    assert_eq!(content, after);
                } else {
                    assert_eq!(plans.len(), 1);
                    let files = BTreeMap::from([(file.to_owned(), content.to_owned())]);
                    assert_eq!(
                        publish::reconstruct_with(&plans[0], &files, &manager)?[file],
                        after
                    );
                }
                let fresh = manager.extract(file, after)?;
                assert_eq!(fresh.len(), 1);
                assert_eq!(fresh[0].name, dep.name);
                assert_eq!(fresh[0].current, target);
                assert!(planner::plan(&cfg, &fresh, &releases)?.is_empty());
            }
            _ => return Err("unknown fixture category".into()),
        }
    }
    Ok(())
}
