//! Exercise provider, planner, and job contracts without external state.
use renovo::{
    isolation::jobs,
    planner::plan_with_diagnostics,
    providers::{edit, extract},
};
use std::collections::BTreeMap;

const FILES: [(&str, &str, &str, &str); 5] = [
    (
        "app/package.json",
        r#"{"devDependencies":{"@org/widget":"^1.2.3"}}"#,
        "npm",
        "npm:@org/widget",
    ),
    (
        "app/Gemfile",
        "gem 'rack', '~> 1.2.3'\n",
        "bundler",
        "rubygems:rack",
    ),
    (
        "Dockerfile",
        "FROM example/app:1.2.3 AS build\r\n",
        "dockerfile",
        "docker:example/app",
    ),
    (
        "Cargo.toml",
        "[dependencies]\nfoo = { package = 'widget', version = '=1.2.3' }\n",
        "cargo",
        "crate:widget",
    ),
    (
        ".github/workflows/test.yml",
        "jobs:\n  test:\n    steps:\n      - uses: org/tool@v1.2.3\n",
        "github-actions",
        "github-tags:org/tool",
    ),
];

#[test]
fn one_group_five_jobs_and_no_followup_updates() -> Result<(), String> {
    let config = r#"{packageRules:[{matchUpdateTypes:["minor"], groupName:"batch"}]}"#;
    let mut releases = BTreeMap::new();
    let mut deps = Vec::new();
    let mut updated = Vec::new();
    for (file, content, manager, key) in FILES {
        let found = extract(file, content)?;
        assert_eq!(found.len(), 1, "{file}");
        assert_eq!(found[0].manager, manager);
        assert_eq!(format!("{}:{}", found[0].datasource, found[0].name), key);
        deps.extend(found);
        releases.insert(key.to_owned(), vec!["1.4.0".into(), "1.2.3".into()]);
    }
    let (groups, warnings) = plan_with_diagnostics(config, &deps, &releases)?;
    assert!(warnings.is_empty());
    assert_eq!(groups.len(), 1);
    let group = &groups[0];
    assert_eq!(group.name, "batch");
    assert_eq!(group.updates.len(), FILES.len());
    let partitions = jobs(group)?;
    assert_eq!(partitions.len(), FILES.len());
    for job in partitions {
        assert_eq!(job.updates.len(), 1);
        let update = &job.updates[0];
        assert_eq!(job.manager, update.dep.manager);
        let (file, content, _, _) = FILES
            .iter()
            .copied()
            .find(|f| f.0 == update.dep.file)
            .ok_or("unknown manifest")?;
        let output = edit(content, update)?;
        assert_eq!(output, content.replace("1.2.3", "1.4.0"));
        assert!(edit(&output, update).is_err());
        let after = extract(file, &output)?;
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].current, update.next);
        updated.extend(after);
    }
    let (second, warnings) = plan_with_diagnostics(config, &updated, &releases)?;
    assert!(warnings.is_empty());
    assert!(second.is_empty());
    Ok(())
}
