use serde_json::{Value, json};
use std::io::{Seek, Write};
use std::process::{Command, Output};

fn invoke(command: &str, data: &[u8]) -> Output {
    invoke_args(&[command], data)
}

fn invoke_args(args: &[&str], data: &[u8]) -> Output {
    let mut input = tempfile::tempfile().unwrap();
    input.write_all(data).unwrap();
    input.rewind().unwrap();
    Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .args(args)
        .stdin(input)
        .output()
        .unwrap()
}

#[test]
fn operations_are_visible_without_returning_rules_or_enabling_writes() {
    let policy = r#"{
        extends:['config:best-practices'],
        automerge:true,
        platformAutomerge:false,
        packageRules:[{matchManagers:['npm'],groupName:'synthetic-private',
                       automergeType:'pr',automerge:true}]
    }"#;
    let actual = invoke("inspect-best-practices", policy.as_bytes());
    assert!(actual.status.success() && actual.stderr.is_empty());
    let report: Value = serde_json::from_slice(&actual.stdout).unwrap();
    assert_eq!(
        report,
        json!({"schema":1,"root_overrides":2,"rule_overrides":2,
        "custom_managers":0,"full_config_supported":false,
        "holds":["automerge","best_practices"]})
    );
    let snapshot = json!({"config":policy,"files":{"package.json":"{}"},"releases":{}});
    let plan = invoke("plan", &serde_json::to_vec(&snapshot).unwrap());
    assert!(!plan.status.success() && plan.stdout.is_empty());
    assert_eq!(plan.stderr, b"renovo: invalid or unsupported config\n");
}

#[test]
fn operational_inspection_fails_closed_on_ambiguous_or_untrusted_inputs() {
    for raw in [
        b"{extends:['config:best-practices'],automerge:true,automerge:false}".as_slice(),
        b"{extends:['config:best-practices'],automerge:'synthetic-private'}",
        b"{extends:['config:best-practices'],extraPrivateSetting:true}",
        b"{extends:['config:best-practices','local>synthetic-private']}",
        b"{extends:['config:best-practices'],postUpdateTasks:{commands:['synthetic-private']}}",
        b"{extends:['config:best-practices'],packageRules:[{automerge:1}]}",
        b"{}",
        b"\xff",
        &vec![b' '; 1_048_577],
    ] {
        for command in [
            "inspect-best-practices",
            "inspect-best-practices-ages",
            "inspect-best-practices-groups",
            "inspect-best-practices-ranges",
        ] {
            let output = invoke(command, raw);
            assert_eq!(output.status.code(), Some(1));
            assert!(output.stdout.is_empty());
            assert_eq!(
                output.stderr,
                b"renovo: invalid or unsupported best practices configuration\n"
            );
        }
    }
}

const PROBE_POLICY: &str = r#"{
    extends:['config:best-practices','group:allNonMajor'],
    minimumReleaseAge:'7 days',
    automerge:true,
    platformAutomerge:false,
    packageRules:[
        {matchManagers:['npm'], matchDepTypes:['devDependencies'],
         matchUpdateTypes:['patch'], minimumReleaseAge:'1 day',
         minimumReleaseAgeBuffer:'10 minutes', groupName:null,
         automerge:false, platformAutomerge:true},
        {matchManagers:['github-actions'], matchUpdateTypes:['digest','pinDigest'],
         groupName:'synthetic-private', automerge:false}
    ]
}"#;

fn check_projection(command: &str, ages: bool) {
    let output = invoke(command, PROBE_POLICY.as_bytes());
    assert!(output.status.success() && output.stderr.is_empty());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut expected = Vec::new();
    for (manager, datasource, dep_type) in [
        ("npm", "npm", Some("dependencies")),
        ("npm", "npm", Some("devDependencies")),
        ("github-actions", "github-tags", Some("action")),
        ("custom.regex", "npm", None),
    ] {
        for kind in ["major", "minor", "patch", "digest", "pinDigest"] {
            let dev_patch = dep_type == Some("devDependencies") && kind == "patch";
            let actions_digest =
                manager == "github-actions" && matches!(kind, "digest" | "pinDigest");
            let mut row = json!({
                "manager":manager,"datasource":datasource,
                "dep_type":dep_type,"update_type":kind,
            });
            if ages {
                let (age, origin) = if dev_patch {
                    (86400, "package_rule")
                } else if datasource == "npm" {
                    (259200, "npm_preset")
                } else {
                    (604800, "repository")
                };
                let buffer = if dev_patch { 600 } else { 1800 };
                row["age_seconds"] = json!(age);
                row["age_source"] = json!(origin);
                row["buffer_seconds"] = json!(buffer);
                row["buffer_source"] = json!(if dev_patch { "package_rule" } else { "default" });
                row["effective_seconds"] = json!(age + buffer);
            } else {
                row["grouped"] =
                    json!((matches!(kind, "minor" | "patch") && !dev_patch) || actions_digest);
                row["automerge"] = json!(!dev_patch && !actions_digest);
                row["platform_automerge"] = json!(dev_patch);
            }
            expected.push(row);
        }
    }
    // Exact output also guards against disclosing group labels, raw
    // selectors or authority-bearing fields outside these observations.
    assert_eq!(
        report,
        json!({"schema":1,"full_config_supported":false,"decisions":expected})
    );
}

#[test]
fn ages_attribute_repository_preset_and_explicit_rule_overrides() {
    check_projection("inspect-best-practices-ages", true);
}

#[test]
fn groups_distinguish_digest_assignments_and_explicit_false_flags() {
    check_projection("inspect-best-practices-groups", false);
}

#[test]
fn npm_range_inspection_keeps_dev_pins_and_distinguishes_ordered_alias_overrides() {
    let policy = r#"{
        extends:['config:best-practices','group:allNonMajor','group:definitelyTyped'],
        rangeStrategy:'replace',npm:{rangeStrategy:'bump'},automerge:true,
        packageRules:[
            {matchDepTypes:['devDependencies'],matchDepNames:['alias'],
             matchPackageNames:['tool'],rangeStrategy:'replace'},
            {matchDepTypes:['devDependencies'],matchDepNames:['alias'],
             matchCurrentValue:'^*',rangeStrategy:'auto',groupName:'synthetic-private'},
            {matchDepTypes:['peerDependencies'],rangeStrategy:'widen'}
        ]
    }"#;
    let output = invoke("inspect-best-practices-ranges", policy.as_bytes());
    assert!(output.status.success() && output.stderr.is_empty());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut expected = Vec::new();
    for section in [
        "dependencies",
        "devDependencies",
        "optionalDependencies",
        "peerDependencies",
    ] {
        for aliased in [false, true] {
            for requirement in ["exact", "caret"] {
                let (configured, strategy) = match (section, aliased, requirement) {
                    ("devDependencies", false, _) => ("pin", "pin"),
                    ("devDependencies", true, "caret") => ("auto", "update-lockfile"),
                    ("devDependencies", true, _) => ("replace", "replace"),
                    ("peerDependencies", _, _) => ("widen", "widen"),
                    _ => ("bump", "bump"),
                };
                expected.push(json!({"dep_type":section,"aliased":aliased,
                    "requirement":requirement,"configured":configured,"strategy":strategy}));
            }
        }
    }
    assert_eq!(
        report,
        json!({"schema":1,"full_config_supported":false,"decisions":expected})
    );
    let input = json!({"files":{"package.json":"{}"},"config":policy,"releases":{}});
    let denied = invoke("plan", &serde_json::to_vec(&input).unwrap());
    assert!(!denied.status.success() && denied.stdout.is_empty());
}

#[test]
fn npm_range_inspection_rejects_unavailable_context_and_unmodeled_presets() {
    for extra in [
        "extends:['config:best-practices','group:all']",
        "extends:['config:best-practices'],packageRules:[{extends:['packages:eslint'],rangeStrategy:'auto'}]",
        "extends:['config:best-practices'],packageRules:[{matchCurrentVersion:'>1.0.0',rangeStrategy:'auto'}]",
        "extends:['config:best-practices'],packageRules:[{matchSourceUrls:['synthetic-private'],rangeStrategy:'replace'}]",
        "extends:['config:best-practices'],packageRules:[{matchCategories:['js'],rangeStrategy:'auto'}]",
    ] {
        let result = invoke(
            "inspect-best-practices-ranges",
            format!("{{{extra}}}").as_bytes(),
        );
        assert!(!result.status.success() && result.stdout.is_empty());
        assert_eq!(
            result.stderr,
            b"renovo: invalid or unsupported best practices configuration\n"
        );
    }
}

#[test]
fn npm_checks_keep_pin_and_pin_digest_distinct_and_apply_explicit_overrides() {
    let args = ["inspect-best-practices-ages", "--npm-checks"];
    let policy = br#"{
        extends:['config:best-practices'],minimumReleaseAge:'7 days',
        packageRules:[
            {matchUpdateTypes:['pin'],minimumReleaseAge:'1 hour'},
            {matchUpdateTypes:['patch'],minimumReleaseAge:null},
            {matchDepTypes:['dependencies'],minimumReleaseAge:'2 days'}
        ]
    }"#;
    let output = invoke_args(&args, policy);
    assert!(output.status.success() && output.stderr.is_empty());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let expected: Vec<_> = [
        ("major", 261000),
        ("minor", 261000),
        ("patch", 0),
        ("pinDigest", 261000),
        ("pin", 5400),
        ("replacement", 0),
        ("lockFileMaintenance", 0),
        ("bump", 0),
        ("lockfileUpdate", 0),
        ("rollback", 0),
    ]
    .into_iter()
    .map(|(kind, age)| {
        json!({
            "update_type":kind,"effective_seconds":age,"missing_timestamp_pending":age>0,
            "internal_checks_filter":"strict","package_manager_floor_seconds":259200,
            "package_manager_sync":false,"synchronized_age_seconds":null
        })
    })
    .collect();
    assert_eq!(
        report,
        json!({"schema":1,"full_config_supported":false,"decisions":expected})
    );

    let optional = std::str::from_utf8(policy).unwrap().replacen(
        "minimumReleaseAge:'7 days'",
        "minimumReleaseAge:'7 days',minimumReleaseAgeBehaviour:'timestamp-optional'",
        1,
    );
    let output = invoke_args(&args, optional.as_bytes());
    assert!(output.status.success() && output.stderr.is_empty());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let mut expected = expected;
    for row in &mut expected {
        row["missing_timestamp_pending"] = json!(false);
    }
    assert_eq!(
        report,
        json!({"schema":1,"full_config_supported":false,"decisions":expected})
    );

    for config in [
        optional.as_str(),
        "{minimumReleaseAgeBehaviour:'timestamp-optional'}",
    ] {
        let snapshot = json!({"config":config,"files":{},"releases":{}});
        let plan = invoke("plan", &serde_json::to_vec(&snapshot).unwrap());
        assert_eq!(plan.status.code(), Some(1));
        assert!(plan.stdout.is_empty());
        assert_eq!(plan.stderr, b"renovo: invalid or unsupported config\n");
    }
}

#[test]
fn npm_checks_reject_unsupported_age_context_or_manager_settings() {
    let args = ["inspect-best-practices-ages", "--npm-checks"];
    for setting in [
        "minimumReleaseAgePackageManagerSync:true",
        "minimumReleaseAgePackageManager:'2 days'",
        "patch:{minimumReleaseAgeBehaviour:'timestamp-optional'}",
        "minimumReleaseAgeBehaviour:'timestamp-optional',patch:{minimumReleaseAgeBehaviour:'timestamp-required'}",
        "internalChecksFilter:'none'",
        "minor:{minimumReleaseAge:'2 days'}",
        "packageRules:[{extends:['group:allNonMajor']}]",
        "packageRules:[{matchSourceUrls:['synthetic-private'],minimumReleaseAge:'1 day'}]",
    ] {
        let policy = format!("{{extends:['config:best-practices'],{setting}}}");
        let output = invoke_args(&args, policy.as_bytes());
        assert!(!output.status.success() && output.stdout.is_empty());
        assert_eq!(
            output.stderr,
            b"renovo: invalid or unsupported best practices configuration\n"
        );
    }
    for invalid in [
        &[args[0], args[1], "extra"][..],
        &["inspect-best-practices", "--npm-checks"],
    ] {
        let output = invoke_args(invalid, b"{extends:['config:best-practices']}");
        assert!(!output.status.success() && output.stdout.is_empty());
    }
}

fn manifest_counts(config: &str, manifest: &str) -> Output {
    let input = json!({"schema":1,"manifest":manifest,"config":config});
    invoke_args(
        &["inspect-best-practices-ranges", "--manifest"],
        input.to_string().as_bytes(),
    )
}

#[test]
fn real_declarations_use_their_aliases_and_requirements_without_returning_them() {
    let config = r#"{
        extends:['config:best-practices'],
        packageRules:[{matchPackageNames:['@private/tool'],matchDepNames:['private-alias'],
                       matchCurrentValue:'^1.2.3',rangeStrategy:'bump'}]
    }"#;
    let manifest = r#"{
        "devDependencies":{"private-alias":"npm:@private/tool@^1.2.3","@private/tool":"^1.2.3","other":"~2.0.1"},
        "peerDependencies":{"other":"*"},"packageManager":"pnpm@12.26.0"
    }"#;
    let result = manifest_counts(config, manifest);
    assert!(result.status.success() && result.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&result.stdout).unwrap(),
        json!({
            "schema":1,"full_config_supported":false,"declarations":5,
            "counts":[
                {"dep_type":"devDependencies","configured":"bump","strategy":"bump","count":1},
                {"dep_type":"devDependencies","configured":"pin","strategy":"pin","count":2},
                {"dep_type":"packageManager","configured":"auto","strategy":"update-lockfile","count":1},
                {"dep_type":"peerDependencies","configured":"auto","strategy":"widen","count":1}
            ]
        })
    );
}

#[test]
fn manifest_range_projection_rejects_partial_or_ambiguous_inputs() {
    for manifest in [
        r#"{"dependencies":{"private":"1.0.0","private":"1.0.0"}}"#,
        r#"{"dependencies":{"private":"file:../private"},"devDependencies":{"valid":"1.2.3"}}"#,
        r#"{"devDependencies":{"private":"*"}}"#,
        r#"{"workspaces":["private"]}"#,
        r#"{"packageManager":"private@1.2.3"}"#,
        r#"{"optionalDependencies":["private"]}"#,
    ] {
        let result = manifest_counts("{extends:['config:best-practices']}", manifest);
        assert!(!result.status.success() && result.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&result.stderr).contains("private"));
    }
    assert!(!manifest_counts("{}", "{}").status.success());
}

#[test]
fn actual_candidate_policy_preserves_alias_rule_precedence_and_age_boundaries() {
    let raw = r#"{
        extends:['config:best-practices'],minimumReleaseAge:'7 days',
        rangeStrategy:'bump',automerge:true,platformAutomerge:false,automergeType:'branch',
        packageRules:[{matchDepNames:['alias'],matchPackageNames:['synthetic-private'],
            matchUpdateTypes:['patch'],minimumReleaseAge:'1 day',
            automerge:false,automergeType:'label',platformAutomerge:true}]
    }"#;
    let manifest = r#"{
        "dependencies":{"runtime":"1.2.3"},
        "devDependencies":{"alias":"npm:synthetic-private@^1.2.3"}
    }"#;
    let cases = [
        ("devDependencies", "alias", "1.2.4", Some(88199)),
        ("devDependencies", "alias", "1.2.4", Some(88200)),
        ("devDependencies", "alias", "1.3.0", Some(261000)),
        ("dependencies", "runtime", "2.0.0", None),
        ("dependencies", "runtime", "1.3.0", Some(-1)),
    ];
    let candidates = cases.map(|(dep_type, dep_name, target, age)| {
        json!({
            "dep_type":dep_type,"dep_name":dep_name,"target":target,"publication_age_seconds":age
        })
    });
    let request = json!({"schema":1,"config":raw,"manifest":manifest,"candidates":candidates});
    let output = invoke(
        "inspect-best-practices-candidates",
        &serde_json::to_vec(&request).unwrap(),
    );
    assert!(output.status.success() && output.stderr.is_empty());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let decision = |section, kind, strategy, seconds, timestamp, pending, auto, platform, merge| {
        json!({"dep_type":section,"update_type":kind,
            "configured_range_strategy":strategy,"range_strategy":strategy,
            "effective_seconds":seconds,"has_timestamp":timestamp,"age_pending":pending,
            "automerge":auto,"platform_automerge":platform,"automerge_type":merge})
    };
    assert_eq!(
        report,
        json!({"schema":1,"full_config_supported":false,"decisions":[
            decision("devDependencies","patch","pin",88200,true,true,false,true,"label"),
            decision("devDependencies","patch","pin",88200,true,false,false,true,"label"),
            decision("devDependencies","minor","pin",261000,true,false,true,false,"branch"),
            decision("dependencies","major","bump",261000,false,true,true,false,"branch"),
            decision("dependencies","minor","bump",261000,true,true,true,false,"branch")
        ]})
    );
    assert!(!String::from_utf8_lossy(&output.stdout).contains("synthetic-private"));

    let plan = json!({"config":raw,"files":{"package.json":manifest},"releases":{}});
    let refused = invoke("plan", &serde_json::to_vec(&plan).unwrap());
    assert_eq!(refused.status.code(), Some(1));
    assert!(refused.stdout.is_empty());
}

#[test]
fn candidate_probe_rejects_missing_declarations_and_unsupported_siblings() {
    let base = json!({
        "schema":1,"config":"{extends:['config:best-practices']}",
        "manifest":"{\"dependencies\":{\"tool\":\"1.2.3\"}}",
        "candidates":[{"dep_type":"dependencies","dep_name":"tool","target":"1.2.4",
            "publication_age_seconds":261000}]
    });
    for (pointer, replacement) in [
        ("/schema", json!(2)),
        (
            "/manifest",
            json!("{\"dependencies\":{\"tool\":\"1.2.3\",\"sibling\":\"file:secret\"}}"),
        ),
        (
            "/manifest",
            json!("{\"dependencies\":{\"tool\":\"1.2.3\",\"tool\":\"1.2.4\"}}"),
        ),
        ("/candidates/0/dep_name", json!("missing")),
        ("/candidates/0/dep_type", json!("devDependencies")),
        ("/candidates/0/target", json!("1.2.2")),
        ("/candidates/0/target", json!("1.2.4-pre")),
        ("/candidates/0/target", json!("9007199254740992.1.0")),
        ("/candidates/0/publication_age_seconds", json!(i64::MIN)),
        (
            "/config",
            json!("{extends:['config:best-practices'],postUpgradeTasks:{}}"),
        ),
        (
            "/config",
            json!(
                "{extends:['config:best-practices'],packageRules:[{matchSourceUrls:['*'],automerge:true}]}"
            ),
        ),
    ] {
        let mut request = base.clone();
        *request.pointer_mut(pointer).unwrap() = replacement;
        let result = invoke(
            "inspect-best-practices-candidates",
            &serde_json::to_vec(&request).unwrap(),
        );
        assert_eq!(result.status.code(), Some(1), "{pointer}");
        assert!(result.stdout.is_empty(), "{pointer}");
        assert_eq!(
            result.stderr, b"renovo: invalid or unsupported npm candidate policy\n",
            "{pointer}"
        );
    }
    let mut request = base;
    request["candidates"] = json!([]);
    let result = invoke(
        "inspect-best-practices-candidates",
        &serde_json::to_vec(&request).unwrap(),
    );
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
}

#[test]
fn actual_candidate_group_verification_does_not_trust_a_substitute_catalog() {
    let request = json!({
        "schema":1,"config":"{extends:['config:best-practices']}",
        "manifest":"{\"dependencies\":{\"synthetic-private\":\"1.2.3\"}}",
        "catalog":"{}","candidates":[{"dep_type":"dependencies","dep_name":"synthetic-private",
            "target":"1.2.4","source_url":null,"expected_group_name":null,"expected_group_slug":null}]
    });
    let output = invoke(
        "inspect-best-practices-candidate-groups",
        &serde_json::to_vec(&request).unwrap(),
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        output.stderr,
        b"renovo: invalid or unsupported npm candidate grouping\n"
    );
}
