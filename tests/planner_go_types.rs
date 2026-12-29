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
        format!("{BODY}tool example.invalid/tool/cmd\n"),
        format!("{BODY}tool (\n example.invalid/tool/cmd\n)\n"),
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
