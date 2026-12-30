//! Repository scope and exact literal replacements in pre-commit manifests.
use renovo::providers;

#[path = "support/provider_fixture.rs"]
mod provider_fixture;

#[test]
fn repository_groups_keep_hooks_and_comments_unchanged() -> Result<(), String> {
    provider_fixture::verify(
        include_str!("../fixtures/precommit-profile.json"),
        "hooks",
        2,
        2,
    )
}

#[test]
fn repository_grants_do_not_cross_managers() {
    use renovo::isolation::{Denied, lookup};
    use serde_json::json;
    let request = |manager: &str| {
        let scope = json!({"repository":"org/repo","workspace":".","manager":manager,
                          "datasource":"gitlab-tags","package":"team/tools"});
        json!({"job":scope,"grant":{"scope":scope,"mode":"public","ttl_seconds":10,
            "endpoint":"https://gitlab.com/api/v4/projects/team%2Ftools/repository/tags"}})
        .to_string()
    };
    assert_eq!(
        lookup::check_route(request("gitlabci-include").as_bytes()),
        Ok(())
    );
    assert_eq!(
        lookup::check_route(request("pre-commit").as_bytes()),
        Err(Denied::OutsideJob)
    );
}

#[test]
fn host_binds_revision_and_malformed_sources_stay_out() -> Result<(), String> {
    let file = ".pre-commit-config.yml";
    let src =
        "repos:\r\n- repo: 'https://github.com/team/tools.git'\r\n  rev: v1.2.3 # keep v1.2.3\r\n";
    let other = src.replace("github.com", "gitlab.com");
    let both = format!(
        "{src}{}",
        other.strip_prefix("repos:\r\n").unwrap_or_default()
    );
    let deps = providers::extract(file, &both)?;
    let [first, second] = deps.as_slice() else {
        return Err("expected both hosts".into());
    };
    assert_eq!(first.name, second.name);
    assert_eq!(first.datasource, "github-tags");
    assert_eq!(second.datasource, "gitlab-tags");
    let update = renovo::Update {
        dep: second.clone(),
        next: "v1.2.5".into(),
    };
    assert_eq!(
        providers::edit(&both, &update)?,
        both.replace(
            "gitlab.com/team/tools.git'\r\n  rev: v1.2.3",
            "gitlab.com/team/tools.git'\r\n  rev: v1.2.5"
        )
    );
    assert!(providers::edit(src, &update).is_err());
    for changed in [
        other.replace("team/tools", "team/../tools"),
        other.replace("team/tools", "team//tools"),
        other.replace("gitlab.com", "gitlab.com.example"),
        other.replace("https://", "http://"),
        other.replace(".git'", ".git?x'"),
        other.replace("team/tools", "team"),
        other.replace("rev: ", "rev:"),
        other.replace(" # keep", "#keep"),
        other.replace("v1.2.3", "main"),
        src.replace("team/tools", "team/subgroup/tools"),
        format!("{other}  rev: v1.2.4\n"),
        format!("{other}  'repo': local\n"),
        format!("{other}  'rev': main\n"),
    ] {
        assert!(providers::extract(file, &changed)?.is_empty(), "{changed}");
        assert!(providers::edit(&changed, &update).is_err());
    }
    Ok(())
}
