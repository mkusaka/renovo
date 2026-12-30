use base64::{Engine, engine::general_purpose::STANDARD};
use renovo::lockfile::yarn::{
    pins::{Preview, preview},
    verify,
};
use serde_json::json;
use std::{
    io::Write,
    process::{Command, Stdio},
};

const MANIFEST: &str = r#"{"description":"^1.0.0","dependencies":{"prod":"^1.0.0"},"devDependencies":{"@org/dev":"^1.0.0","extra":"~0.1.0"},"peerDependencies":{"@org/dev":"*"}}"#;

fn graph() -> String {
    let fragment = "ab".repeat(20);
    let digest = STANDARD.encode([42; 64]);
    format!(
        r#"# Example lockfile
# yarn lockfile v1

prod@^1.0.0:
  version "1.2.3"
  resolved "https://registry.yarnpkg.com/prod/-/prod-1.2.3.tgz#{fragment}"
  integrity sha512-{digest}
  dependencies:
    "@org/dev" "*"

"@org/dev@*", "@org/dev@^1.0.0":
  version "1.2.3"
  resolved "https://registry.yarnpkg.com/@org/dev/-/dev-1.2.3.tgz#{fragment}"
  integrity sha512-{digest}

extra@~0.1.0:
  version "0.1.3"
  resolved "https://registry.yarnpkg.com/extra/-/extra-0.1.3.tgz#{fragment}"
  integrity sha512-{digest}
"#
    )
}

fn run(manifest: &str, lock: &str) -> Result<Preview, &'static str> {
    let req = json!({"schema":1,"manifest":manifest,"lock":lock}).to_string();
    preview(req.as_bytes())
}

#[test]
fn direct_dev_selectors_only_are_rekeyed() -> Result<(), &'static str> {
    for text in [graph(), graph().replace('\n', "\r\n")] {
        let expected = verify(MANIFEST, &text)?;
        let view = run(MANIFEST, &text)?;
        assert_eq!(view.pins, 2);
        assert_eq!(
            view.manifest,
            MANIFEST
                .replace(r#""@org/dev":"^1.0.0""#, r#""@org/dev":"1.2.3""#)
                .replace("~0.1.0", "0.1.3")
        );
        assert_eq!(
            view.lock,
            text.replace("@org/dev@^1.0.0", "@org/dev@1.2.3")
                .replace("extra@~0.1.0", "extra@0.1.3")
        );
        assert_eq!(verify(&view.manifest, &view.lock)?, expected);
        let again = run(&view.manifest, &view.lock)?;
        assert_eq!(again.pins, 0);
        assert_eq!(again.manifest, view.manifest);
        assert_eq!(again.lock, view.lock);
    }
    Ok(())
}

#[test]
fn incoming_selectors_are_retained_and_exact_selectors_reused() -> Result<(), &'static str> {
    let shared = graph()
        .replace(r#""@org/dev@*", "#, "")
        .replace(r#""@org/dev" "*""#, r#""@org/dev" "^1.0.0""#);
    let collision = graph()
        .replace("@org/dev@*", "@org/dev@1.2.3")
        .replace(r#""@org/dev" "*""#, r#""@org/dev" "1.2.3""#);
    let both = collision.replace(
        "    \"@org/dev\" \"1.2.3\"",
        "    \"@org/dev\" \"1.2.3\"\n    extra \"~0.1.0\"",
    );
    let both = both.replace("extra@~0.1.0:", "extra@0.1.3, extra@~0.1.0:");
    let both = format!("{both}  dependencies:\n    extra \"0.1.3\"\n");
    for (text, expected) in [
        (shared, r#""@org/dev@1.2.3", "@org/dev@^1.0.0":"#),
        (collision, r#""@org/dev@1.2.3":"#),
        (both, r#""@org/dev@1.2.3":"#),
    ] {
        let before = verify(MANIFEST, &text)?;
        let view = run(MANIFEST, &text)?;
        assert_eq!(view.pins, 2);
        assert!(view.lock.lines().any(|line| line == expected));
        assert_eq!(
            view.lock.contains("extra@0.1.3, extra@~0.1.0:"),
            text.contains("extra@0.1.3, extra@~0.1.0:")
        );
        let after = verify(&view.manifest, &view.lock)?;
        assert_eq!(before.edges, after.edges);
        assert_eq!(before.records, after.records);
        let again = run(&view.manifest, &view.lock)?;
        assert_eq!(again.pins, 0);
        assert_eq!(again.lock, view.lock);
    }
    Ok(())
}

#[test]
fn rejects_invalid_ranges_and_inconsistent_graphs() {
    assert!(
        run(
            &MANIFEST.replace("~0.1.0", "0"),
            &graph().replace("~0.1.0", "0")
        )
        .is_err()
    );
    assert!(
        run(
            MANIFEST,
            &graph().replace("@org/dev@^1.0.0", "@org/dev@^2.0.0")
        )
        .is_err()
    );
    assert!(run(&MANIFEST.replace("~0.1.0", r#"~0.1.\u0030"#), &graph()).is_err());
}

#[test]
fn preview_failure_never_prints_input_content() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg("preview-yarn-dev-pins")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let data = json!({"schema":1,"manifest":MANIFEST,"lock":graph(),"extra":"private-sentinel"});
    child
        .stdin
        .take()
        .unwrap()
        .write_all(data.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("private-sentinel"));
}

#[test]
fn optional_policy_requires_all_dev_declarations_and_never_changes_the_graph_result()
-> Result<(), Box<dyn std::error::Error>> {
    use renovo::lockfile::yarn::pins::preview_with_policy;
    let original = run(MANIFEST, &graph())?;
    for (config, source) in [
        ("{extends:[':pinDevDependencies']}", "pin_dev_dependencies"),
        (
            "{extends:['config:best-practices'],npm:{enabled:true,groupSingleUpdates:true}}",
            "best_practices",
        ),
        (
            "{extends:['config:best-practices'],npm:{rangeStrategy:'replace'},packageRules:[{matchDepTypes:['dependencies'],rangeStrategy:'bump'},{matchDepNames:['prod'],rangeStrategy:'replace'}]}",
            "best_practices",
        ),
        (
            "{packageRules:[{matchDepTypes:['devDependencies'],rangeStrategy:'pin'}]}",
            "package_rule",
        ),
        (
            "{extends:['config:best-practices','group:allNonMajor','group:definitelyTyped'],rangeStrategy:'bump',prHourlyLimit:0}",
            "best_practices",
        ),
    ] {
        let input =
            json!({"schema":1,"manifest":MANIFEST,"lock":graph(),"config":config}).to_string();
        assert!(preview(input.as_bytes()).is_err());
        let checked = preview_with_policy(input.as_bytes())?;
        assert_eq!(serde_json::to_value(checked.policy_source)?, source);
        assert!(!checked.full_config_supported);
        assert_eq!(checked.preview.manifest, original.manifest);
        assert_eq!(checked.preview.lock, original.lock);
        assert_eq!(checked.preview.pins, 2);
    }
    Ok(())
}

#[test]
fn policy_rejects_missing_fields_conflicting_overrides_and_unrelated_rules() {
    use renovo::lockfile::yarn::pins::preview_with_policy;
    let base = json!({"schema":1,"manifest":MANIFEST,"lock":graph()});
    assert!(preview_with_policy(base.to_string().as_bytes()).is_err());
    for config in [
        "{}",
        "{extends:[':pinDependencies']}",
        "{extends:[':pinDevDependencies'],enabled:false}",
        "{extends:['config:best-practices'],ignorePresets:[':pinDevDependencies']}",
        "{extends:['config:best-practices'],packageRules:[{matchDepTypes:['devDependencies'],rangeStrategy:'bump'}]}",
        "{extends:['config:best-practices'],packageRules:[{matchPackageNames:['extra'],enabled:false}]}",
        "{extends:['config:best-practices'],packageRules:[{matchPackageNames:['extra'],rangeStrategy:'replace'}]}",
        "{extends:['config:best-practices'],packageRules:[{matchFileNames:['package.json'],matchDepNames:['@org/dev'],rangeStrategy:'auto'}]}",
        "{extends:['config:best-practices'],packageRules:[{matchCurrentValue:'^*',rangeStrategy:'replace'}]}",
        "{extends:['config:best-practices'],packageRules:[{matchPackageNames:['extra'],ignoreDeps:['extra']}]}",
        "{extends:['config:best-practices'],ignorePaths:['package.json']}",
        "{extends:['config:best-practices'],enabledManagers:['cargo']}",
        "{extends:['config:best-practices'],schedule:'on monday'}",
        "{extends:['config:best-practices'],npm:{schedule:'* 1 * * MON'}}",
        "{extends:['config:best-practices'],npm:{schedule:null}}",
        "{extends:['config:best-practices'],npm:{enabled:false}}",
        "{extends:['config:best-practices'],npm:{ignoreDeps:['extra']}}",
        "{extends:['config:best-practices'],npm:{ignorePaths:['package.json']}}",
        "{extends:['config:best-practices'],npm:{includePaths:['nested/**']}}",
        "{extends:['config:best-practices'],npm:{updateInternalDeps:false}}",
        "{extends:['config:best-practices'],unknown:true}",
        "{extends:[':pinDevDependencies'],extends:[':pinDevDependencies']}",
        "{packageRules:[{matchDepTypes:['devDependencies'],matchPackageNames:['extra'],rangeStrategy:'pin'}]}",
    ] {
        let mut envelope = base.clone();
        envelope["config"] = config.into();
        assert!(
            preview_with_policy(envelope.to_string().as_bytes()).is_err(),
            "{config}"
        );
    }
}

#[test]
fn subset_preview_validates_skipped_declarations_and_preserves_their_ranges()
-> Result<(), Box<dyn std::error::Error>> {
    use renovo::lockfile::yarn::pins::{preview_selected, preview_with_policy};
    let config = "{extends:['config:best-practices'],packageRules:[{matchDepNames:['extra'],rangeStrategy:'bump'}]}";
    let request = |manifest: &str, lock: &str| {
        json!({"schema":1,"manifest":manifest,"lock":lock,"config":config}).to_string()
    };
    let input = request(MANIFEST, &graph());
    assert!(preview_with_policy(input.as_bytes()).is_err());
    let result = preview_selected(input.as_bytes())?;
    assert_eq!(result.excluded_declarations, Some(1));
    assert_eq!(result.preview.pins, 1);
    assert_eq!(
        result.preview.manifest,
        MANIFEST.replace(r#""@org/dev":"^1.0.0""#, r#""@org/dev":"1.2.3""#)
    );
    assert!(result.preview.lock.contains("~0.1.0"));
    let repeat =
        preview_selected(request(&result.preview.manifest, &result.preview.lock).as_bytes())?;
    assert_eq!(repeat.preview.pins, 0);
    assert_eq!(repeat.preview.lock, result.preview.lock);
    let invalid = graph().replace("~0.1.0", "~0.2.0");
    assert!(preview_selected(request(MANIFEST, &invalid).as_bytes()).is_err());
    assert!(
        preview_selected(
            input
                .replace(
                    "matchDepNames:['extra']",
                    "matchDepTypes:['devDependencies']"
                )
                .as_bytes()
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn supplied_candidates_must_reproduce_the_full_policy_and_graph()
-> Result<(), Box<dyn std::error::Error>> {
    use renovo::lockfile::yarn::pins::{preview_selected, verify_candidate};
    let config = "{extends:['config:best-practices'],packageRules:[{matchDepNames:['extra'],rangeStrategy:'bump'}]}";
    let mut request = json!({"schema":1,"manifest":MANIFEST,"lock":graph(),"config":config});
    let subset = preview_selected(request.to_string().as_bytes())?;
    request["candidate_manifest"] = json!(subset.preview.manifest);
    request["candidate_lock"] = json!(subset.preview.lock);
    let verify = |value: &serde_json::Value, selected| {
        verify_candidate(value.to_string().as_bytes(), selected)
    };
    assert_eq!(
        serde_json::to_value(verify(&request, true)?)?,
        json!({"schema":1,"pins":1,"excluded_declarations":1,"repeat_pins":0,"full_config_supported":false})
    );
    assert!(verify(&request, false).is_err());
    for field in ["manifest", "lock", "candidate_manifest", "candidate_lock"] {
        let mut changed = request.clone();
        changed[field] = json!(format!("{}\n", request[field].as_str().unwrap()));
        assert!(verify(&changed, true).is_err(), "{field}");
    }
    let mut unchanged = request.clone();
    unchanged["manifest"] = request["candidate_manifest"].clone();
    unchanged["lock"] = request["candidate_lock"].clone();
    assert!(verify(&unchanged, true).is_err());
    request["config"] = json!("{extends:[':pinDevDependencies']}");
    assert!(verify(&request, true).is_err());
    let all = preview_selected(
        json!({"schema":1,"manifest":MANIFEST,"lock":graph(),"config":request["config"]})
            .to_string()
            .as_bytes(),
    )?;
    request["candidate_manifest"] = json!(all.preview.manifest);
    request["candidate_lock"] = json!(all.preview.lock);
    assert_eq!(verify(&request, false)?.pins, 2);
    request["unknown"] = json!(true);
    assert!(verify(&request, false).is_err());
    Ok(())
}

#[path = "support/pin_head.rs"]
mod pin_head;

#[test]
fn committed_policy_rejects_ambiguous_or_stale_originals() -> Result<(), Box<dyn std::error::Error>>
{
    let config = "{extends:['config:best-practices'],packageRules:[{matchDepNames:['extra'],rangeStrategy:'bump'}]}";
    let input = json!({"schema":1,"manifest":MANIFEST,"lock":graph(),"config":config});
    let result = renovo::lockfile::yarn::pins::preview_selected(input.to_string().as_bytes())?;
    pin_head::check(
        "verify-yarn-dev-pins",
        "yarn.lock",
        MANIFEST,
        &graph(),
        &result.preview.manifest,
        &result.preview.lock,
    )
}

#[test]
fn age_groups_follow_verified_yarn_roots_and_ignore_shared_transitive_selectors()
-> Result<(), String> {
    use renovo::planner::{TimeContext, plan_with_files};
    use std::collections::BTreeMap;
    let config = r#"{rangeStrategy:'bump',groupName:'recent',packageRules:[{matchCurrentAge:'>= 1 day',groupName:'old'}]}"#;
    let time = TimeContext {
        now: 100000,
        published: BTreeMap::from([
            ("npm:prod".into(), BTreeMap::from([("1.2.3".into(), 13600)])),
            (
                "npm:@org/dev".into(),
                BTreeMap::from([("1.2.3".into(), 13601)]),
            ),
            (
                "npm:extra".into(),
                BTreeMap::from([("0.1.3".into(), 13600)]),
            ),
        ]),
    };
    let releases = BTreeMap::from([
        ("npm:prod".into(), vec!["1.2.3".into(), "1.3.0".into()]),
        ("npm:@org/dev".into(), vec!["1.2.3".into(), "1.3.0".into()]),
        ("npm:extra".into(), vec!["0.1.3".into(), "0.2.0".into()]),
    ]);
    let deps = renovo::providers::extract("package.json", MANIFEST)?;
    let check = |files: &BTreeMap<String, String>| {
        plan_with_files(
            &[config],
            &BTreeMap::new(),
            &deps,
            &releases,
            Some(&time),
            None,
            Some(files),
        )
    };
    let files = BTreeMap::from([
        ("package.json".to_string(), MANIFEST.to_owned()),
        ("yarn.lock".into(), graph()),
    ]);
    let (groups, warnings) = check(&files)?;
    assert!(warnings.is_empty());
    assert_eq!(groups.len(), 2);
    assert_eq!(groups.iter().map(|g| g.updates.len()).sum::<usize>(), 3);
    for group in groups {
        for update in group.updates {
            assert_eq!(
                group.name,
                if update.dep.name == "@org/dev" {
                    "recent"
                } else {
                    "old"
                }
            );
        }
    }
    let mut competing = files.clone();
    competing.insert("package-lock.json".into(), "{}".into());
    assert!(check(&competing).is_err());
    for invalid in [
        graph().replace("prod@^1.0.0", "prod@^1.1.0"),
        graph().replace("registry.yarnpkg.com", "registry.invalid"),
        graph().replace("    \"@org/dev\" \"*\"", "    \"@org/dev\" \"^9.0.0\""),
    ] {
        let mut broken = files.clone();
        broken.insert("yarn.lock".into(), invalid);
        assert!(check(&broken).is_err());
    }
    Ok(())
}
