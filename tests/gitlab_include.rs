//! Static GitLab project includes, checked independently of CI image jobs.
use renovo::providers;

#[path = "support/provider_fixture.rs"]
mod provider_fixture;

#[test]
fn mapping_and_list_apply_repository_rules_and_keep_comments() -> Result<(), String> {
    provider_fixture::verify(
        include_str!("../fixtures/gitlab-include-profile.json"),
        "gitlab",
        2,
        2,
    )
}

#[test]
fn mapping_requires_one_project_pin_and_literal_file() -> Result<(), String> {
    let path = ".gitlab-ci.yml";
    let src = "include:\r\n  file: '/ci/test.yml'\r\n  ref: 'v1.2.3' # retain\r\n  project: group/team/tools\r\n";
    let deps = providers::extract(path, src)?;
    let [dep] = deps.as_slice() else {
        return Err("expected one include".into());
    };
    assert_eq!(dep.manager, "gitlabci-include");
    assert_eq!(dep.datasource, "gitlab-tags");
    assert_eq!(dep.name, "group/team/tools");
    let update = renovo::Update {
        dep: dep.clone(),
        next: "v1.2.4".into(),
    };
    assert_eq!(
        providers::edit(src, &update)?,
        src.replace("v1.2.3", "v1.2.4")
    );
    for changed in [
        src.replace("/ci/test.yml", "../external.yml"),
        src.replace("'/ci/test.yml'", "[a.yml, b.yml]"),
        src.replace("group/team/tools", "$CI_PROJECT_PATH"),
        src.replace("v1.2.3", "main"),
        src.replace("ref: ", "ref:"),
        src.replace(" # retain", "#part"),
        src.replace("  ref:", "    ref:"),
        src.replace("  file:", "  remote:"),
        format!("{src}  file: /other.yml\n"),
        format!("{src}  rules:\n    - when: never\n"),
        format!("{src}  - project: other/tools\n"),
    ] {
        assert!(providers::extract(path, &changed)?.is_empty(), "{changed}");
        assert!(providers::edit(&changed, &update).is_err());
    }
    for extra in ["  project: other/repo", "  ref: v2.0.0", "include:"] {
        assert!(providers::extract(path, &format!("{src}{extra}\n")).is_err());
    }
    let second = src.replace("group/team/tools", "other/team/tools");
    assert_eq!(
        providers::extract(path, &format!("{src}---\n{second}"))?.len(),
        2
    );
    Ok(())
}
