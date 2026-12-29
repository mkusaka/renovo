//! Synthetic counterpart to the hash-checked public manifest overlay.
use renovo::{isolation, planner, providers, publish};
use std::collections::BTreeMap;

#[test]
fn joined_group_rejects_each_omitted_file_and_partial_same_file_edit() -> Result<(), String> {
    let files: BTreeMap<String, String> = [
        (
            "package.json",
            r#"{"dependencies":{"one":"1.2.3","two":"1.2.3"}}"#,
        ),
        ("Cargo.toml", "[dependencies]\nthree = \"1.2.3\"\n"),
        (
            "go.mod",
            "module example.org/app\nrequire example.org/four v1.2.3\n",
        ),
        ("Gemfile", "gem 'five', '1.2.3'\n"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect();
    let mut deps = Vec::new();
    let mut releases = BTreeMap::new();
    for (file, source) in &files {
        for dep in providers::extract(file, source)? {
            let version = if dep.manager == "bundler" {
                "2.0.0"
            } else {
                "1.2.4"
            };
            releases.insert(
                format!("{}:{}", dep.datasource, dep.name),
                vec![version.to_owned()],
            );
            deps.push(dep);
        }
    }
    assert_eq!(deps.len(), 5);
    let mut config = serde_json::json!({"packageRules":[{
        "matchManagers":["bundler","cargo","gomod","npm"],"groupName":"review"
    }]});
    let split = planner::plan(&config.to_string(), &deps, &releases)?;
    assert_eq!(split.len(), 2);
    config["separateMajorMinor"] = false.into();
    let groups = planner::plan(&config.to_string(), &deps, &releases)?;
    let [group] = groups.as_slice() else {
        return Err("expected a shared group".into());
    };
    assert_eq!(group.name, "review");
    assert_eq!(group.updates.len(), 5);
    let jobs = isolation::jobs(group)?;
    assert_eq!(jobs.len(), 4);
    for job in jobs {
        assert!(job.updates.iter().all(|u| u.dep.manager == job.manager));
    }

    let revision = "a".repeat(40);
    let patch = publish::reconstruct(group, &files)?;
    assert_eq!(patch.len(), 4);
    publish::validate(group, &files, &patch, &revision, &revision)?;
    for file in files.keys() {
        let mut cut = patch.clone();
        cut.remove(file);
        assert!(publish::validate(group, &files, &cut, &revision, &revision).is_err());
        let mut stale = files.clone();
        stale.insert(file.clone(), patch[file].clone());
        assert!(publish::reconstruct(group, &stale).is_err());
    }
    let mut partial = patch.clone();
    let npm = partial.get_mut("package.json").unwrap();
    assert_eq!(npm.matches("1.2.4").count(), 2);
    *npm = npm.replacen("1.2.4", "1.2.3", 1);
    assert!(publish::validate(group, &files, &partial, &revision, &revision).is_err());
    Ok(())
}
