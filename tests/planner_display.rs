//! Group presentation never changes executable identities or approval keys.
use renovo::{
    Dependency,
    planner::{plan_report_with_files, plan_with_files},
};
use std::collections::BTreeMap;

fn dep(name: &str, file: &str) -> Dependency {
    Dependency {
        manager: "npm".into(),
        datasource: "npm".into(),
        name: name.into(),
        current: "1.0.0".into(),
        file: file.into(),
    }
}

#[test]
fn presentation_is_optional_and_does_not_change_operational_groups() -> Result<(), String> {
    let presets = BTreeMap::new();
    let releases = BTreeMap::from([
        ("npm:a".into(), vec!["2.0.0".into()]),
        ("npm:b".into(), vec!["2.0.0".into()]),
    ]);
    let deps = [
        dep("a", "package.json"),
        dep("a", "web/package.json"),
        dep("b", "app/package.json"),
    ];
    let id = "Tools [weekly] (major)";
    for count in 1..=3 {
        let input = &deps[..count];
        let default = "{groupName:'Tools',groupSlug:'weekly'}";
        let expected = plan_with_files(&[default], &presets, input, &releases, None, None, None)?;
        for mode in [None, Some(false), Some(true)] {
            let config = mode.map_or_else(
                || default.into(),
                |flag| {
                    format!("{{groupName:'Tools',groupSlug:'weekly',groupSingleUpdates:{flag}}}")
                },
            );
            let report =
                plan_report_with_files(&[&config], &presets, input, &releases, None, None, None)?;
            assert_eq!(report.groups, expected.0);
            assert_eq!(report.warnings, expected.1);
            assert_eq!(report.groups[0].name, id);
            assert_eq!(report.display_names.is_some(), mode.is_some());
            if let Some(labels) = report.display_names {
                let visible = count == 3 || mode == Some(true);
                assert_eq!(
                    labels.get(id).map(String::as_str),
                    visible.then_some("Tools")
                );
            }
        }
    }
    Ok(())
}

#[test]
fn ungrouped_updates_have_no_display_name_and_invalid_scopes_fail() -> Result<(), String> {
    let run = |config: &str| {
        plan_report_with_files(
            &[config],
            &BTreeMap::new(),
            &[dep("a", "package.json")],
            &BTreeMap::from([("npm:a".into(), vec!["1.1.0".into()])]),
            None,
            None,
            None,
        )
    };
    let report = run("{groupSingleUpdates:true}")?;
    assert_eq!(report.groups[0].name, "npm:a");
    assert_eq!(report.display_names, Some(BTreeMap::new()));
    for config in [
        "{groupSingleUpdates:null}",
        "{npm:{groupSingleUpdates:null}}",
        "{patch:{groupSingleUpdates:1}}",
        "{digest:{groupSingleUpdates:true}}",
        "{groupSingleUpdates:'false'}",
        "{packageRules:[{matchPackageNames:['a'],groupSingleUpdates:null}]}",
        "{packageRules:[{matchPackageNames:['a'],groupSingleUpdates:'true'}]}",
    ] {
        assert!(run(config).is_err());
    }
    Ok(())
}

#[test]
fn singleton_rules_override_root_in_order_for_the_winning_update() -> Result<(), String> {
    let deps = [dep("a", "package.json"), dep("b", "package.json")];
    let releases = BTreeMap::from([
        ("npm:a".into(), vec!["1.1.0".into(), "2.0.0".into()]),
        ("npm:b".into(), vec!["1.1.0".into()]),
    ]);
    let run = |config: &str| {
        plan_report_with_files(
            &[config],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            None,
        )
    };
    let expected = run("{groupName:'Tools {{depName}}'}")?;
    for root in ["", "groupSingleUpdates:true,", "groupSingleUpdates:false,"] {
        let config = format!(
            r#"{{{root}groupName:'Tools {{{{depName}}}}',packageRules:[
            {{matchManagers:['npm'],groupSingleUpdates:false}},
            {{matchPackageNames:['a'],matchUpdateTypes:['major'],groupSingleUpdates:true}}
        ]}}"#
        );
        let report = run(&config)?;
        assert_eq!(report.groups, expected.groups);
        assert_eq!(report.groups.len(), 3);
        assert_eq!(
            report.display_names,
            Some(BTreeMap::from([(
                "Tools a (major)".into(),
                "Tools a".into()
            )]))
        );
    }
    Ok(())
}

#[test]
fn singleton_file_rule_uses_canonical_declaration_order() -> Result<(), String> {
    let config = "{groupName:'Tools',packageRules:[{matchFileNames:['api/package.json'],groupSingleUpdates:true}]}";
    let mut deps = [dep("a", "web/package.json"), dep("a", "api/package.json")];
    let releases = BTreeMap::from([("npm:a".into(), vec!["1.1.0".into()])]);
    for _ in 0..2 {
        let report = plan_report_with_files(
            &[config],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            None,
        )?;
        assert_eq!(report.groups.len(), 1);
        assert_eq!(report.groups[0].updates.len(), 2);
        assert_eq!(
            report.display_names,
            Some(BTreeMap::from([("Tools".into(), "Tools".into())]))
        );
        deps.reverse();
    }
    Ok(())
}

#[test]
fn manager_and_kind_override_only_their_singletons() -> Result<(), String> {
    let deps = [dep("a", "package.json")];
    let releases = BTreeMap::from([("npm:a".into(), vec!["1.1.0".into(), "2.0.0".into()])]);
    for (settings, minor, major) in [
        ("npm:{groupSingleUpdates:true}", true, true),
        ("bun:{groupSingleUpdates:true}", false, false),
        ("minor:{groupSingleUpdates:true}", true, false),
        (
            "groupSingleUpdates:true,npm:{groupSingleUpdates:false},major:{groupSingleUpdates:true}",
            false,
            true,
        ),
        (
            "groupSingleUpdates:true,major:{groupSingleUpdates:false},packageRules:[{matchUpdateTypes:['major'],groupSingleUpdates:true}]",
            true,
            true,
        ),
    ] {
        let config = format!("{{groupName:'Tools',{settings}}}");
        let report = plan_report_with_files(
            &[&config],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            None,
        )?;
        assert_eq!(report.groups.len(), 2);
        let labels = report.display_names.ok_or("expected labels")?;
        assert_eq!(labels.contains_key("Tools"), minor, "{settings}");
        assert_eq!(labels.contains_key("Tools (major)"), major, "{settings}");
    }
    Ok(())
}

mod cli {
    use serde_json::{Value, json};
    use std::{
        io::Write,
        process::{Command, Output, Stdio},
    };
    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

    fn run(args: &[&str], input: &Value) -> Result<Output> {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_renovo"));
        cmd.env_clear();
        if let Some(path) = std::env::var_os("LLVM_PROFILE_FILE") {
            cmd.env("LLVM_PROFILE_FILE", path);
        }
        let mut child = cmd
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        child
            .stdin
            .take()
            .ok_or("no stdin")?
            .write_all(&serde_json::to_vec(input)?)?;
        Ok(child.wait_with_output()?)
    }

    fn report(input: &Value) -> Result<Value> {
        let result = run(&["plan"], input)?;
        assert!(result.status.success() && result.stderr.is_empty());
        Ok(serde_json::from_slice(&result.stdout)?)
    }

    #[test]
    fn equal_labels_cannot_select_a_patch_or_combine_jobs() -> Result<()> {
        let mut input = json!({
            "files":{"package.json":r#"{"dependencies":{"a":"1.0.0"}}"#,"Dockerfile":"FROM example:1.0.0\n"},
            "config":"{groupName:'Tools',groupSlug:'{{manager}}'}",
            "releases":{"npm:a":["1.1.0"],"docker:example":["1.1.0"]}
        });
        let baseline = report(&input)?;
        assert_eq!(baseline["groups"].as_array().unwrap().len(), 2);
        for mode in [false, true] {
            input["config"] = json!(
                json!({"groupName":"Tools","groupSlug":"{{manager}}","groupSingleUpdates":mode})
                    .to_string()
            );
            let mut planned = report(&input)?;
            for g in planned["groups"].as_array_mut().unwrap() {
                let display = g.as_object_mut().unwrap().remove("display_group_name");
                assert_eq!(
                    display,
                    Some(if mode { json!("Tools") } else { Value::Null })
                );
            }
            assert_eq!(planned, baseline);
            let denied = run(&["patch", "Tools"], &input)?;
            assert!(!denied.status.success() && denied.stdout.is_empty());
            let patch = run(&["patch", "Tools [npm]"], &input)?;
            assert!(patch.status.success());
            let files: Value = serde_json::from_slice(&patch.stdout)?;
            assert_eq!(
                files,
                json!({"package.json":r#"{"dependencies":{"a":"1.1.0"}}"#})
            );
        }
        Ok(())
    }

    #[test]
    fn projected_branch_label_follows_the_first_named_upgrade_after_merging() -> Result<()> {
        let capture: Value = serde_json::from_str(include_str!("fixtures/preset_collisions.json"))?;
        for (case, id, name, jobs) in [
            ("template", "manager-updatetype", "npm minor", 2),
            ("explicit", "Clipped [jest-monorepo] (major)", "Clipped", 1),
        ] {
            let mut input: Value = serde_json::from_str(include_str!(
                "../fixtures/presets/recommended.snapshot.json"
            ))?;
            let mut options = capture["cases"][case]["options"].clone();
            options["extends"] = json!(["renovo:recommendedGroups"]);
            input["config"] = json!(options.to_string());
            let baseline = report(&input)?;
            for mode in [false, true] {
                options["groupSingleUpdates"] = json!(mode);
                input["config"] = json!(options.to_string());
                let mut plan = report(&input)?;
                let groups = plan["groups"].as_array_mut().unwrap();
                let merged = groups
                    .iter()
                    .find(|g| g["name"] == id)
                    .ok_or("missing projected group")?;
                assert_eq!(merged["display_group_name"], json!(name));
                assert_eq!(merged["jobs"].as_array().unwrap().len(), jobs);
                for g in groups {
                    assert!(
                        g.as_object_mut()
                            .unwrap()
                            .remove("display_group_name")
                            .is_some()
                    );
                }
                assert_eq!(plan, baseline);
            }
        }
        Ok(())
    }
}
