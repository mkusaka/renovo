//! Typed Go manager policy differs from untyped snapshot compatibility.
use renovo::{Group, planner::plan_with_files, providers, publish};
use std::collections::BTreeMap;

const FILE: &str = "go.mod";
const BODY: &str = "module example.invalid/main\r\n\r\ngo 1.23\r\ntoolchain go1.24.1\r\nrequire (\r\n\texample.invalid/regular v1.0.0\r\n\texample.invalid/tool v1.0.0 // indirect\r\n)\r\n";

fn run(body: &str, config: &str, indirect: bool) -> Result<Vec<Group>, String> {
    let deps = providers::extract(FILE, body)?;
    let files = BTreeMap::from([(FILE.into(), body.into())]);
    let mut releases = BTreeMap::from([
        ("go:example.invalid/regular".into(), vec!["v1.0.1".into()]),
        ("golang-version:go".into(), vec!["1.24.2".into()]),
    ]);
    if indirect {
        releases.insert("go:example.invalid/tool".into(), vec!["v1.0.1".into()]);
    }
    let (groups, warnings) = plan_with_files(
        &[config],
        &BTreeMap::new(),
        &deps,
        &releases,
        None,
        None,
        Some(&files),
    )?;
    assert!(warnings.is_empty());
    Ok(groups)
}

#[test]
fn apply_prelookup_defaults_only_for_requested_go_types() -> Result<(), String> {
    for config in [
        "{groupName:'{{depType}}'}",
        "{packageRules:[{matchManagers:['gomod'],matchDepTypes:['*'],groupName:'{{depType}}'}]}",
    ] {
        let groups = run(BODY, config, false)?;
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].name, "require");
        assert_eq!(groups[1].name, "toolchain");
        let files = BTreeMap::from([(FILE.into(), BODY.into())]);
        assert_eq!(
            publish::reconstruct(&groups[0], &files)?[FILE],
            BODY.replace("regular v1.0.0", "regular v1.0.1")
        );
        assert_eq!(
            publish::reconstruct(&groups[1], &files)?[FILE],
            BODY.replace("go1.24.1", "go1.24.2")
        );
    }
    for config in [
        "{groupName:'legacy'}",
        "{groupName:'legacy',packageRules:[{matchManagers:['npm'],matchDepTypes:['devDependencies'],enabled:false}]}",
        "{groupName:'legacy',packageRules:[{matchPackageNames:['other'],matchDepTypes:['indirect'],enabled:false}]}",
    ] {
        let groups = run(BODY, config, true)?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].updates.len(), 3);
    }
    Ok(())
}

#[test]
fn indirect_opt_in_must_precede_lookup_and_never_overrides_ignored_names() -> Result<(), String> {
    let enable = "{matchDepTypes:['indirect'],enabled:true}";
    let disable = "{matchDepTypes:['indirect'],enabled:false}";
    let ignore = "{matchDepTypes:['indirect'],ignoreDeps:['example.invalid/tool']}";
    for (rules, allowed) in [
        (format!("{disable},{enable}"), true),
        (format!("{enable},{disable}"), false),
        (format!("{ignore},{enable}"), false),
        (format!("{enable},{ignore}"), false),
        (
            "{matchDepTypes:['indirect'],matchUpdateTypes:['patch'],enabled:true}".into(),
            false,
        ),
    ] {
        let config = format!("{{groupName:'all',packageRules:[{rules}]}}");
        let groups = run(BODY, &config, allowed)?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].updates.len(), if allowed { 3 } else { 2 });
    }
    Ok(())
}

#[test]
fn reject_unmodeled_tools_stale_context_and_multiword_comments() {
    let config = "{groupName:'{{depType}}'}";
    for body in [
        format!("{BODY}tool example.invalid/tool/cmd // unsupported\n"),
        format!("{BODY}tool (\n example.invalid/tool/../cmd\n)\n"),
        format!("{BODY}tool example.invalid/tool/cmd\nreplace example.invalid/tool => ./local\n"),
        format!("{BODY}tool example.invalid/tool/cmd\nrequire example.invalid/tool/cmd bad\n"),
        format!("{BODY}tool example.invalid/tool/{}\n", "a".repeat(1025)),
        format!("{BODY}tool example.invalid/tool/{}a\n", "a/".repeat(64)),
        format!("{BODY}{}", "tool example.invalid/tool/cmd\n".repeat(4097)),
        BODY.replace("// indirect", "// indirect custom"),
        BODY.replace("toolchain go1.24.1", "toolchain go1.24.1 // pinned"),
        BODY.replace("\texample.invalid/tool", "example.invalid/tool"),
        BODY.replace("example.invalid/regular", "example.invalid/tool"),
    ] {
        assert!(run(&body, config, true).is_err());
    }
}

#[test]
fn source_identity_and_case_sensitive_indirect_marker() -> Result<(), String> {
    let config = "{groupName:'{{depType}}'}";
    let changed = BODY.replace("// indirect", "// Indirect");
    let groups = run(&changed, config, true)?;
    assert_eq!(groups[0].name, "require");
    assert_eq!(groups[0].updates.len(), 2);
    let deps = providers::extract(FILE, BODY)?;
    let files = BTreeMap::from([(
        FILE.into(),
        BODY.replace("regular v1.0.0", "regular v1.1.0"),
    )]);
    assert!(
        plan_with_files(
            &[config],
            &BTreeMap::new(),
            &deps,
            &BTreeMap::new(),
            None,
            None,
            Some(&files)
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn tool_directives_promote_only_the_longest_matching_module() -> Result<(), String> {
    let base = "module example.invalid/root
go 1.24
require (
    example.invalid/project v1.0.0 // indirect
    example.invalid/project/sub v1.0.0 // indirect
    example.invalid/project/sub2 v1.0.0 // indirect
    example.invalid/other v1.0.0 // indirect
)
";
    for (tool, names) in [
        (
            "tool example.invalid/project/sub/cmd/agent\n",
            vec!["project/sub"],
        ),
        (
            "tool (\n    example.invalid/project/sub/cmd/agent\n    example.invalid/other\n)\n",
            vec!["other", "project/sub"],
        ),
        (
            "tool example.invalid/project/subset/tool\n",
            vec!["project"],
        ),
        ("tool example.invalid/projectextra\n", vec![]),
        ("tool example.invalid/project/sub2\n", vec!["project/sub2"]),
    ] {
        let body = format!("{base}{tool}");
        let files = BTreeMap::from([(FILE.into(), body.clone())]);
        let deps = providers::extract(FILE, &body)?;
        assert_eq!(deps.len(), 4);
        let releases = names
            .iter()
            .map(|n| (format!("go:example.invalid/{n}"), vec!["v1.0.1".into()]))
            .collect();
        let (groups, warnings) = plan_with_files(
            &["{groupName:'{{depType}}'}"],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            Some(&files),
        )?;
        assert!(warnings.is_empty());
        if names.is_empty() {
            assert!(groups.is_empty());
            continue;
        }
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "indirect");
        let mut expected = body;
        for name in names {
            expected = expected.replace(
                &format!("example.invalid/{name} v1.0.0"),
                &format!("example.invalid/{name} v1.0.1"),
            );
        }
        assert_eq!(publish::reconstruct(&groups[0], &files)?[FILE], expected);
    }
    Ok(())
}

#[test]
fn tool_defaults_never_override_explicit_disables_or_ignores() -> Result<(), String> {
    let body = format!(
        "{}tool example.invalid/tool/cmd\n",
        BODY.replace("go 1.23", "go 1.24")
    );
    for config in [
        "{groupName:'{{depType}}',packageRules:[{matchDepTypes:['indirect'],enabled:false}]}",
        "{groupName:'{{depType}}',ignoreDeps:['example.invalid/tool']}",
        "{groupName:'{{depType}}',packageRules:[{matchDepTypes:['indirect'],ignoreDeps:['example.invalid/tool']}]}",
    ] {
        let groups = run(&body, config, false)?;
        assert_eq!(groups.len(), 2);
        assert!(groups.iter().all(|group| group.name != "indirect"));
    }
    Ok(())
}

#[test]
fn age_uses_stable_module_tags_after_indirect_defaults() -> Result<(), String> {
    use renovo::planner::TimeContext;
    let config = "{groupName:'recent',packageRules:[{matchCurrentAge:'>= 1 day',groupName:'old'}]}";
    let check = |pin: &str, candidate: &str, age: u64, indirect: bool| {
        let comment = if indirect { " // indirect" } else { "" };
        let body = format!(
            "module example.invalid/main\n\nrequire example.invalid/regular {pin}{comment}\n"
        );
        let deps = providers::extract(FILE, &body)?;
        assert_eq!(deps.len(), 1);
        let key = "go:example.invalid/regular".to_owned();
        let time = TimeContext {
            now: 100000,
            published: BTreeMap::from([(
                key.clone(),
                BTreeMap::from([(pin.into(), 100000 - age)]),
            )]),
        };
        plan_with_files(
            &[config],
            &BTreeMap::new(),
            &deps,
            &BTreeMap::from([(key, vec![candidate.into()])]),
            (!indirect).then_some(&time),
            None,
            Some(&BTreeMap::from([(FILE.into(), body)])),
        )
    };
    for (age, expected) in [(86399, "recent"), (86400, "old")] {
        let (groups, warnings) = check("v1.0.0", "v1.1.0", age, false)?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, expected);
    }
    assert!(check("v1.0.0", "v1.1.0", 86400, true)?.0.is_empty());
    assert!(check("v1.0.0", "1.1.0", 86400, false).is_err());
    assert!(check("v1.0.0-20250102030405-abcdef012345", "v1.1.0", 86400, false).is_err());
    Ok(())
}
