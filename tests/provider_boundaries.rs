//! Snapshot-only managers and intentionally denied artifact mutations.
use renovo::{
    Dependency, Group, Update,
    custom::CustomManagers,
    isolation::{self, Denied, lookup},
    planner, providers, publish,
};
use serde_json::json;
use std::collections::BTreeMap;

fn require_closed_route(manager: &str, datasource: &str) {
    let scope = json!({
        "repository":"example/project","workspace":".","manager":manager,
        "datasource":datasource,"package":"widget",
    });
    let request = json!({
        "job":scope,
        "grant":{"scope":scope,"endpoint":"https://example.invalid/metadata","mode":"public","ttl_seconds":30},
    });
    assert_eq!(
        lookup::check(request.to_string().as_bytes()),
        Err(Denied::OutsideJob),
        "{manager}"
    );
}

#[test]
fn artifact_only_inputs_never_authorize_a_direct_patch() -> Result<(), String> {
    for (manager, datasource, path, text) in [
        (
            "git-submodules",
            "git-refs",
            ".gitmodules",
            "[submodule \"widget\"]\n\tpath = lib/widget\n\turl = https://example.invalid/widget.git\n\tbranch = v1.2.3\n",
        ),
        ("hermit", "hermit", "bin/.widget-1.2.3.pkg", ""),
        (
            "homebrew",
            "github-releases",
            "Formula/widget.rb",
            "url \"https://github.com/org/widget/archive/refs/tags/v1.2.3.tar.gz\"\nsha256 \"placeholder\"\n",
        ),
        (
            "copier",
            "git-tags",
            ".copier-answers.yml",
            "_src_path: https://github.com/org/widget.git\n_commit: v1.2.3\n",
        ),
        (
            "batect-wrapper",
            "github-releases",
            "batect",
            "VERSION=\"1.2.3\"\nCHECKSUM=\"placeholder\"\n",
        ),
    ] {
        assert!(providers::extract(path, text)?.is_empty(), "{path}");
        let dep = Dependency {
            manager: manager.into(),
            datasource: datasource.into(),
            name: "widget".into(),
            file: path.into(),
            current: "1.2.3".into(),
        };
        let update = Update {
            dep,
            next: "1.4.5".into(),
        };
        assert!(providers::edit(text, &update).is_err(), "{path}");
        let group = Group {
            name: "forged".into(),
            updates: vec![update],
        };
        assert!(
            publish::reconstruct(&group, &BTreeMap::from([(path.into(), text.into())])).is_err(),
            "{path}"
        );
        require_closed_route(manager, datasource);
    }
    Ok(())
}

#[test]
fn bun_catalog_and_npm_dependencies_keep_distinct_jobs_and_reject_lockfiles() -> Result<(), String>
{
    let file = "package.json";
    let text =
        r#"{"catalog":{"widget":"1.2.3"},"dependencies":{"widget":"catalog:","other":"1.2.3"}}"#;
    let files = BTreeMap::from([(file.to_owned(), text.to_owned())]);
    let deps = providers::extract(file, text)?;
    let releases = BTreeMap::from([
        ("npm:widget".to_owned(), vec!["1.4.5".to_owned()]),
        ("npm:other".to_owned(), vec!["1.4.5".to_owned()]),
    ]);
    let groups = planner::plan("{groupName:'shared'}", &deps, &releases)?;
    let [group] = groups.as_slice() else {
        return Err("expected a shared group".into());
    };
    assert_eq!(
        isolation::jobs(group)?
            .iter()
            .map(|j| j.manager.as_str())
            .collect::<Vec<_>>(),
        ["bun", "npm"]
    );
    let patch = publish::reconstruct(group, &files)?;
    assert_eq!(patch[file], text.replace("1.2.3", "1.4.5"));
    let revision = "a".repeat(40);
    publish::validate(group, &files, &patch, &revision, &revision)?;
    for path in ["bun.lock", "bun.lockb"] {
        assert!(providers::extract(path, text)?.is_empty());
        let mut proposal = patch.clone();
        proposal.insert(path.into(), "unverified".into());
        assert!(publish::validate(group, &files, &proposal, &revision, &revision).is_err());
    }
    require_closed_route("bun", "docker");
    Ok(())
}

#[test]
fn custom_managers_group_offline_but_receive_no_registry_route() -> Result<(), String> {
    let config = r#"{
        "groupName":"custom",
        "customManagers":[
            {"customType":"regex","managerFilePatterns":["tool.txt"],"matchStrings":["(?<depName>[a-z]+)=(?<currentValue>[0-9.]+)"],"datasourceTemplate":"npm"},
            {"customType":"jsonata","fileFormat":"json","managerFilePatterns":["tools.json"],"matchStrings":["tools.{ \"depName\": name, \"currentValue\": version, \"datasource\": \"npm\" }"]}
        ]
    }"#;
    let files = BTreeMap::from([
        ("tool.txt".to_string(), "widget=1.2.3\n".to_string()),
        (
            "tools.json".to_string(),
            r#"{"tools":[{"name":"example","version":"1.2.3"}]}"#.to_string(),
        ),
    ]);
    let custom = CustomManagers::parse(config)?;
    let mut deps = Vec::new();
    for (path, text) in &files {
        deps.extend(custom.extract(path, text)?);
    }
    let releases = BTreeMap::from([
        ("npm:widget".to_owned(), vec!["1.4.5".to_owned()]),
        ("npm:example".to_owned(), vec!["1.4.5".to_owned()]),
    ]);
    let groups = planner::plan(config, &deps, &releases)?;
    let [group] = groups.as_slice() else {
        return Err("expected one custom group".into());
    };
    let patch = publish::reconstruct_with(group, &files, &custom)?;
    assert_eq!(patch.len(), 2);
    for (path, text) in files {
        assert_eq!(patch[&path], text.replace("1.2.3", "1.4.5"));
    }
    for manager in ["custom.regex", "custom.jsonata"] {
        assert!(deps.iter().any(|d| d.manager == manager));
        require_closed_route(manager, "npm");
    }
    Ok(())
}
