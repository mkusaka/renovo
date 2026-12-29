//! Offline runtime inputs use observed releases, separate from the action tag.
use renovo::{
    isolation::{Denied, lookup},
    planner, providers, publish,
};
use serde_json::json;
use std::collections::BTreeMap;

const FILE: &str = ".github/workflows/runtime.yml";

fn setup(runtime: &str, tag: &str) -> String {
    format!(
        "jobs:\n  build:\n    steps:\n      - uses: actions/setup-{runtime}@v5\n        with:\n          {runtime}-version: {tag} # pin\n"
    )
}

#[test]
fn actual_reference_workflow_keeps_setup_commit_and_rejects_live_grants() -> Result<(), String> {
    let file = ".github/workflows/reference.yml";
    let body = include_str!("../.github/workflows/reference.yml");
    let deps = providers::extract(file, body)?;
    let runtime = deps
        .iter()
        .find(|d| d.name == "actions/node-versions")
        .ok_or("runtime not found")?;
    assert_eq!(runtime.current, "24");
    assert_eq!(runtime.datasource, "github-releases");
    let scope = json!({"repository":"example/sample","workspace":".github/workflows","manager":runtime.manager,"datasource":runtime.datasource,"package":runtime.name});
    let mut request = json!({"job":scope,"grant":{"scope":scope,"endpoint":"https://registry.example.invalid/releases","mode":"public","ttl_seconds":30}});
    assert_eq!(
        lookup::check(request.to_string().as_bytes()),
        Err(Denied::OutsideJob)
    );
    request["grant"]["scope"]["datasource"] = "github-tags".into();
    assert_eq!(
        lookup::check(request.to_string().as_bytes()),
        Err(Denied::OutsideJob)
    );
    let catalog = BTreeMap::from([(
        "github-releases:actions/node-versions".into(),
        vec!["24.3.0-3".into(), "26.1.2-44".into()],
    )]);
    let groups = planner::plan("{}", std::slice::from_ref(runtime), &catalog)?;
    let [group] = groups.as_slice() else {
        return Err("expected one runtime update".into());
    };
    let output = publish::reconstruct(group, &BTreeMap::from([(file.into(), body.into())]))?;
    assert_eq!(
        output[file],
        body.replace("node-version: '24'", "node-version: '26'")
    );
    Ok(())
}

#[test]
fn runtime_updates_preserve_precision_and_skip_non_release_builds() -> Result<(), String> {
    for (name, version, next, release) in [
        ("go", "'1.23'", "'1.24'", "1.24.3-7"),
        ("node", "20", "22", "22.15.0-1"),
        ("python", "3.11.4", "3.11.9", "3.11.9"),
    ] {
        let source = setup(name, version);
        let deps = providers::extract(FILE, &source)?;
        let [action, tool] = deps.as_slice() else {
            return Err("expected action and runtime".into());
        };
        assert_eq!(action.datasource, "github-tags");
        assert_eq!(tool.name, format!("actions/{name}-versions"));
        let mut candidates: Vec<_> = [
            "99.0.0-beta",
            "v98.0.0",
            "97.0",
            "96.0.0-",
            "94.0.0-2-3",
            "93.0.0+123",
            release,
        ]
        .map(String::from)
        .into();
        candidates.extend((0..40).map(|i| format!("0.1.{i}-1")));
        let catalog = BTreeMap::from([(format!("github-releases:{}", tool.name), candidates)]);
        let config = "{packageRules:[{matchDatasources:['github-tags'],enabled:false}]}";
        let (groups, warnings) = planner::plan_with_diagnostics(config, &deps, &catalog)?;
        assert!(warnings.is_empty());
        let [group] = groups.as_slice() else {
            return Err("expected one runtime group".into());
        };
        let updated = providers::edit(&source, &group.updates[0])?;
        assert_eq!(updated, setup(name, next));
        assert!(planner::plan(config, &providers::extract(FILE, &updated)?, &catalog)?.is_empty());
    }
    Ok(())
}

#[test]
fn minimum_age_is_bound_to_original_build_tag() -> Result<(), String> {
    let deps = providers::extract(FILE, &setup("go", "'1.23'"))?;
    let key = "github-releases:actions/go-versions".to_owned();
    let releases = BTreeMap::from([(key.clone(), vec!["1.24.1-17".into()])]);
    let config = "{minimumReleaseAge:'1 day',packageRules:[{matchDatasources:['github-tags'],enabled:false}]}";
    for tag in ["1.24.1", "1.24.1-17"] {
        let time = planner::TimeContext {
            now: 300_000,
            published: BTreeMap::from([(key.clone(), BTreeMap::from([(tag.into(), 1)]))]),
        };
        let (groups, warnings) =
            planner::plan_at(&[config], &BTreeMap::new(), &deps, &releases, Some(&time))?;
        assert_eq!(groups.len(), usize::from(tag.ends_with("-17")));
        assert_eq!(warnings.is_empty(), tag.ends_with("-17"));
    }
    Ok(())
}

#[test]
fn mixed_action_contexts_never_claim_foreign_inputs() -> Result<(), String> {
    for body in [
        setup("node", "${{ matrix.node-version }}"),
        setup("node", "'20.x'"),
        setup("node", "'current'"),
        setup("go", "1.10"),
        setup("python", "'3.10'").replace("python-version:", "python-version-file:"),
        setup("node", "'20'").replace("node-version:", "go-version:"),
        setup("node", "'20'").replace("actions/setup-node", "other/setup-node"),
        setup("node", "'20'").replace("with:", "env:"),
    ] {
        assert!(
            !providers::extract(FILE, &body)?
                .iter()
                .any(|d| d.datasource == "github-releases")
        );
    }
    Ok(())
}
