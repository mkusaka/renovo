//! Pinned minimatch alternatives in file selectors, including negated paths.
use renovo::{
    Dependency,
    planner::{plan, plan_layers, plan_with_diagnostics},
};
use serde_json::json;
use std::collections::BTreeMap;

const FILES: [&str; 6] = [
    "package.json",
    "web/package.json",
    "web/tools/package.json",
    "web/.private/package.json",
    ".ci/package.json",
    "@(web|.ci)/package.json",
];

fn input(files: &[&str]) -> (Vec<Dependency>, BTreeMap<String, Vec<String>>) {
    let deps = files
        .iter()
        .enumerate()
        .map(|(index, file)| Dependency {
            manager: "npm".into(),
            datasource: "npm".into(),
            current: "1.0.0".into(),
            name: format!("tool-{index}"),
            file: (*file).into(),
        })
        .collect::<Vec<_>>();
    let releases = deps
        .iter()
        .map(|d| (format!("npm:{}", d.name), vec!["1.1.0".into()]))
        .collect();
    (deps, releases)
}

fn selected(patterns: &[&str]) -> Result<Vec<String>, String> {
    selected_files(patterns, &FILES)
}

fn selected_files(patterns: &[&str], files: &[&str]) -> Result<Vec<String>, String> {
    let (deps, releases) = input(files);
    let config = json!({"packageRules":[{"matchFileNames":patterns,"groupName":"selected"}]});
    let groups = plan(&config.to_string(), &deps, &releases)?;
    let mut names = groups
        .iter()
        .filter(|group| group.name == "selected")
        .flat_map(|group| group.updates.iter().map(|u| u.dep.file.clone()))
        .collect::<Vec<_>>();
    names.sort_unstable();
    Ok(names)
}

#[test]
fn literal_affixes_bind_to_every_alternative_in_a_single_segment() -> Result<(), String> {
    let files = [
        "apps/foo-client/package.json",
        "apps/bar-client/src/package.json",
        "apps/bar-server/package.json",
        "apps/foo/package.json",
        "apps/bar-client-old/package.json",
        "apps/abar-client/package.json",
    ];
    let selected = |pattern| selected_files(&[pattern], &files);
    assert_eq!(selected("apps/@(FOO|bar)-client/**")?, [files[1], files[0]]);
    assert_eq!(
        selected("apps/bar-@(client|server)/**")?,
        [files[1], files[2]]
    );
    assert_eq!(selected("apps/b@(ar|az)-client/**")?, [files[1]]);
    assert_eq!(selected("apps/*/p@(ack|ost)age.json")?.len(), 5);
    assert_eq!(selected("apps/**/package.@(json|toml)")?.len(), 6);
    assert_eq!(
        selected_files(&["apps/**", "!apps/@(foo|bar)-client/**"], &files)?,
        [files[5], files[4], files[2], files[3]]
    );
    Ok(())
}

#[test]
fn whole_segment_alternatives_preserve_order_independent_exclusions() -> Result<(), String> {
    assert_eq!(
        selected(&["@(WEB|.ci)/package.json"])?,
        [FILES[4], FILES[1]]
    );
    assert_eq!(
        selected(&["web/**/@(package.json|Cargo.toml)"])?,
        [FILES[3], FILES[1], FILES[2]]
    );
    for patterns in [
        ["**/package.json", "!@(web|.ci)/**"],
        ["!@(web|.ci)/**", "**/package.json"],
    ] {
        assert_eq!(selected(&patterns)?, [FILES[5], FILES[0]]);
    }
    assert_eq!(
        selected(&["!**/@(tools|.private)/**", "!.ci/**"])?,
        [FILES[5], FILES[0], FILES[1]]
    );
    assert_eq!(
        selected(&["web/**", "!**/@(tools|.private)/**"])?,
        [FILES[1]]
    );
    Ok(())
}

#[test]
fn escapes_and_regexes_keep_their_original_meaning() -> Result<(), String> {
    assert_eq!(selected(&[r"\@(web|.ci)/package.json"])?, [FILES[5]]);
    assert_eq!(selected(&[r"/^@\(web\|\.ci\)//"])?, [FILES[5]]);
    assert_eq!(
        selected(&[r"/^web\/(tools|\.private)\//"])?,
        [FILES[3], FILES[2]]
    );
    assert_eq!(selected(&["{web,.ci}/package.json"])?, [FILES[4], FILES[1]]);
    Ok(())
}

#[test]
fn excluded_files_cannot_block_an_inherited_group_on_missing_releases() -> Result<(), String> {
    let (deps, mut releases) = input(&FILES);
    releases.remove("npm:tool-2");
    let parent = "{matchFileNames:['web/**','!**/@(tools|.private)/**'],groupName:'site'}";
    let presets = BTreeMap::from([("local:site".into(), parent.into())]);
    let config = "{packageRules:[{extends:['local:site']}]}";
    let (groups, warnings) = plan_layers(&[config], &presets, &deps, &releases)?;
    assert_eq!(warnings, ["npm:tool-2: missing releases"]);
    let group = groups
        .iter()
        .find(|group| group.name == "site")
        .ok_or("missing site group")?;
    assert_eq!(group.updates.len(), 1);
    assert_eq!(group.updates[0].dep.file, FILES[1]);

    let config =
        "{packageRules:[{matchFileNames:['web/@(tools|.private)/package.json'],groupName:'site'}]}";
    let (groups, warnings) = plan_with_diagnostics(config, &deps, &releases)?;
    assert_eq!(warnings, ["npm:tool-2: missing releases"]);
    assert!(!groups.iter().any(|group| group.name == "site"));
    Ok(())
}

#[test]
fn multiple_segments_preserve_the_product_and_negate_the_whole_path() -> Result<(), String> {
    let pattern = "@(WEB|api)/@(tools|.private)/package.@(toml|json)";
    assert_eq!(selected(&[pattern])?, [FILES[3], FILES[2]]);
    assert_eq!(
        selected(&[&format!("!{pattern}")])?,
        [FILES[4], FILES[5], FILES[0], FILES[1]]
    );
    let limit = "@(web|api)/@(tools|.private)/package.@(json|toml|yaml|yml|xml|ini|lock|cfg)";
    assert_eq!(selected(&[limit])?, [FILES[3], FILES[2]]);
    Ok(())
}

#[test]
fn malformed_or_unbounded_extglobs_do_not_become_literal_paths() {
    for pattern in [
        "web/@(one|two",
        "web/@(one|)/package.json",
        "web/@(one)/package.json",
        "web/*@(one|two).json",
        "web/@(one|two)?.json",
        "@(web|api)@(one|two)",
        "@(a|b|c)/@(x|y|z|w)/@(one|two|three)",
        "@(a|@(b|c))",
        "**/@(one|../two)/**",
        "@(web|*)/**",
        "web/!(foo|bar)/**",
        "web/+(foo|bar)/**",
        &format!("@(a|{})", "b".repeat(129)),
        &format!("@({})", ["x"; 33].join("|")),
        &format!("{}/@(a|b)", "x".repeat(4096)),
    ] {
        assert!(selected(&[pattern]).is_err(), "{pattern}");
    }
}
