//! Source identities come from the snapshot, never inferred from package names.
use renovo::{Dependency, Group, planner::plan_with_sources, providers};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Input {
    config: String,
    files: BTreeMap<String, String>,
    releases: BTreeMap<String, Vec<String>>,
    sources: BTreeMap<String, Option<String>>,
}
fn fixture() -> Input {
    serde_json::from_str(include_str!("../fixtures/oracle/sources.snapshot.json")).unwrap()
}

fn run(input: &Input, deps: &[Dependency]) -> Result<Vec<Group>, String> {
    let (groups, warnings) = plan_with_sources(
        &[&input.config],
        &BTreeMap::new(),
        deps,
        &input.releases,
        None,
        Some(&input.sources),
    )?;
    assert!(warnings.is_empty());
    Ok(groups)
}

#[test]
fn source_groups_match_pinned_renovate_reference() -> Result<(), String> {
    compare(
        fixture(),
        include_str!("../fixtures/oracle/sources.reference.json"),
    )
}

#[test]
fn mixed_group_presets_match_pinned_renovate_reference() -> Result<(), String> {
    let input =
        serde_json::from_str(include_str!("../fixtures/oracle/ecosystems.snapshot.json")).unwrap();
    compare(
        input,
        include_str!("../fixtures/oracle/ecosystems.reference.json"),
    )
}

fn compare(input: Input, reference: &str) -> Result<(), String> {
    let deps = providers::extract("package.json", &input.files["package.json"])?;
    let groups = run(&input, &deps)?;
    let reference: serde_json::Value = serde_json::from_str(reference).unwrap();
    let mut expected: Vec<Group> = serde_json::from_value(reference["groups"].clone()).unwrap();
    expected.sort_by(|a, b| a.name.cmp(&b.name));
    for group in &mut expected {
        group.updates.sort_by(|a, b| a.dep.name.cmp(&b.dep.name));
    }
    assert_eq!(groups, expected);
    assert_eq!(reference["warnings"], serde_json::json!([]));
    Ok(())
}

#[test]
fn rejects_partial_metadata_and_noncanonical_or_credentialed_urls() -> Result<(), String> {
    let mut input = fixture();
    let deps = providers::extract("package.json", &input.files["package.json"])?;
    input.sources.remove("npm:react-helper");
    assert!(run(&input, &deps).is_err());
    for url in [
        "http://example.invalid/r",
        "https://example.invalid/r?x",
        "https://example.invalid/r#y",
        "https://example.invalid/../r",
        "https://user@example.invalid/r",
        "file:///example",
    ] {
        input
            .sources
            .insert("npm:react-helper".into(), Some(url.into()));
        let error = run(&input, &deps).unwrap_err();
        assert_eq!(error, "invalid source URL");
    }
    Ok(())
}

#[test]
fn source_rules_compose_with_filters_and_absent_metadata() -> Result<(), String> {
    let mut input = fixture();
    input.config=r#"{extends:['group:all','group:octokitMonorepo'],packageRules:[
        {matchSourceUrls:['https://github.com/facebook/**','!**/jest'],matchManagers:['npm'],groupName:'facebook'}
    ]}"#.into();
    input.sources.insert(
        "npm:other".into(),
        Some("https://github.com/octokit/core.js".into()),
    );
    let deps = providers::extract("package.json", &input.files["package.json"])?;
    let groups = run(&input, &deps)?;
    assert_eq!(groups.len(), 3);
    assert_eq!(groups[0].updates.len(), 4);
    assert_eq!(groups[1].name, "facebook");
    assert_eq!(groups[1].updates[0].dep.name, "react");
    assert_eq!(groups[2].name, "octokit monorepo");
    assert_eq!(groups[2].updates[0].dep.name, "other");
    Ok(())
}

#[test]
fn pinned_repository_presets_preserve_aliases_and_boundaries() -> Result<(), String> {
    let input: Input =
        serde_json::from_str(include_str!("../fixtures/oracle/monorepos.snapshot.json")).unwrap();
    assert_eq!(input.sources.len(), 72);
    compare(
        input,
        include_str!("../fixtures/oracle/monorepos.reference.json"),
    )
}

#[test]
fn platform_grouping_uses_only_canonical_source_hosts() -> Result<(), String> {
    let mut input = fixture();
    let deps = providers::extract("package.json", &input.files["package.json"])?;
    input.config=r#"{groupName:'other',packageRules:[{matchJsonata:["$detectPlatform(sourceUrl) = 'github'"],groupName:'hosted'}]}"#.into();
    let target = "npm:react-helper".to_string();
    for (source, label) in [
        (Some("https://github.com/example/widget"), "hosted"),
        (
            Some("https://github.intranet:8443/example/widget"),
            "hosted",
        ),
        (Some("https://example.invalid/github.com/widget"), "other"),
        (Some("https://bitbucket-github.example.org/widget"), "other"),
        (Some("https://github.visualstudio.com/widget"), "other"),
        (None, "other"),
    ] {
        input
            .sources
            .insert(target.clone(), source.map(str::to_string));
        let groups = run(&input, &deps)?;
        let group = groups
            .iter()
            .find(|g| g.updates.iter().any(|u| u.dep.name == "react-helper"))
            .unwrap();
        assert_eq!(group.name, label);
    }
    input.sources.remove(&target);
    assert!(run(&input, &deps).is_err());
    input.sources.insert(
        target,
        Some("https://user@github.com/example/widget".into()),
    );
    assert_eq!(run(&input, &deps).unwrap_err(), "invalid source URL");
    Ok(())
}

#[test]
fn platform_labels_never_select_authority_or_registry_policy() -> Result<(), String> {
    let mut input = fixture();
    let deps = providers::extract("package.json", &input.files["package.json"])?;
    let rule = r#"{packageRules:[{matchJsonata:["$detectPlatform(sourceUrl) = 'github'"],groupName:'hosted'}]}"#;
    for bad in [
        rule.replace("github", "unknown"),
        rule.replace("sourceUrl", "registryUrl"),
        rule.replace("groupName:", "enabled:true,groupName:"),
        rule.replace("groupName:", "ignoreDeps:['react'],groupName:"),
        rule.replace("groupName:", "minimumReleaseAge:'0 days',groupName:"),
    ] {
        input.config = bad;
        assert!(run(&input, &deps).is_err());
    }
    Ok(())
}

#[test]
fn jsonata_source_patterns_are_grouping_only_and_need_explicit_evidence() -> Result<(), String> {
    let mut input = fixture();
    let deps = providers::extract("package.json", &input.files["package.json"])?;
    let key = "npm:react-helper".to_string();
    for (expression, selected) in [
        ("sourceUrl='https://github.com/org/core'", true),
        ("sourceUrl='https://github.com/org/Core'", false),
        ("$contains(sourceUrl,'github.com/org/')", true),
        ("$contains(sourceUrl,'/ORG/')", false),
        ("$uppercase(sourceUrl)='HTTPS://GITHUB.COM/ORG/CORE'", true),
        ("$substringAfter(sourceUrl,'github.com/')='org/core'", true),
        ("$substring(sourceUrl,-4)='core'", true),
        ("$split(sourceUrl,'/')[-2]='org'", true),
        ("$count($split(sourceUrl,'/'))=5", true),
        (
            "sourceUrl in ['https://github.com/org/core','https://github.com/org/tool']",
            true,
        ),
        (
            "$matchRegexOrGlob(sourceUrl,['https://github.com/org/**','!**/core'])",
            false,
        ),
        (
            "$matchRegexOrGlob(sourceUrl,'!https://gitlab.com/**')",
            true,
        ),
        (
            "$detectPlatform(sourceUrl)='github' and $matchRegexOrGlob(sourceUrl,'**/org/**')",
            true,
        ),
    ] {
        let config = serde_json::json!({"groupName":"other","packageRules":[{"matchJsonata":[expression],"groupName":"selected"}]});
        input.config = config.to_string();
        for (source, expected) in [
            (Some("https://github.com/org/core".to_owned()), selected),
            (None, false),
        ] {
            input.sources.insert(key.clone(), source);
            let groups = run(&input, &deps)?;
            let group = groups
                .iter()
                .find(|g| g.updates.iter().any(|u| u.dep.name == "react-helper"))
                .unwrap();
            assert_eq!(group.name == "selected", expected, "{expression}");
        }
        input.sources.remove(&key);
        assert!(run(&input, &deps).is_err());
        input.sources.insert(key.clone(), None);
        let mut invalid = config;
        invalid["packageRules"][0]["enabled"] = false.into();
        input.config = invalid.to_string();
        assert!(run(&input, &deps).is_err());
    }
    for invalid in [
        "$not(sourceUrl='foo')",
        "sourceUrl!='foo'",
        "$lowercase(sourceUrl)!='foo'",
        "$not($contains(sourceUrl,'foo'))",
        "$count($split(sourceUrl,'/'))=0",
    ] {
        input.config =
            serde_json::json!({"packageRules":[{"matchJsonata":[invalid],"groupName":"invalid"}]})
                .to_string();
        assert!(run(&input, &deps).is_err());
    }
    input.config =
        r#"{packageRules:[{matchJsonata:["depName='sourceUrl'"],enabled:false}]}"#.into();
    run(&input, &deps)?;
    Ok(())
}
