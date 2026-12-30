//! Python package roles and holds based on original TOML declarations.
use renovo::{Group, planner::plan_with_files, providers, publish};
use std::collections::BTreeMap;

#[path = "support/provider_fixture.rs"]
mod provider_fixture;

#[test]
fn project_group_edits_keep_optional_and_project_versions() -> Result<(), String> {
    provider_fixture::verify(
        include_str!("../fixtures/pep621-profile.json"),
        "python",
        3,
        2,
    )
}

fn run(file: &str, body: &str, config: &str) -> Result<Vec<Group>, String> {
    let deps = providers::extract(file, body)?;
    assert!(!deps.is_empty());
    let files = BTreeMap::from([(file.into(), body.into())]);
    let releases = BTreeMap::from([("pypi:demo".into(), vec!["1.1.0".into()])]);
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
fn static_python_sections_preserve_extras_markers_and_version_prefixes() -> Result<(), String> {
    for (file, body, role) in [
        (
            "src/pyproject.toml",
            "[project]\ndependencies=['demo[tools]==1.0.0; python_version > \"3.0\"']",
            "project.dependencies",
        ),
        (
            "pyproject.toml",
            "[project.optional-dependencies]\nqa=['demo==1.0.0']",
            "project.optional-dependencies",
        ),
        (
            "pyproject.toml",
            "[dependency-groups]\nqa=['demo==1.0.0']",
            "dependency-groups",
        ),
        (
            "legacy/pyproject.toml",
            "[tool.poetry.dependencies]\ndemo='1.0.0'",
            "dependencies",
        ),
        (
            "pyproject.toml",
            "[tool.poetry.dev-dependencies]\ndemo={version='1.0.0'}",
            "dev-dependencies",
        ),
        ("apps/Pipfile", "[packages]\ndemo='==1.0.0'", "packages"),
        (
            "Pipfile",
            "[dev-packages]\ndemo={version='==1.0.0'}",
            "dev-packages",
        ),
    ] {
        let config = format!(
            r#"{{packageRules:[{{matchDepTypes:['{role}'],groupName:'py {{{{depType}}}}'}}]}}"#
        );
        let groups = run(file, body, &config)?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, format!("py {role}"));
        let files = BTreeMap::from([(file.into(), body.into())]);
        assert_eq!(
            publish::reconstruct(&groups[0], &files)?[file],
            body.replace("1.0.0", "1.1.0")
        );
    }
    Ok(())
}

#[test]
fn disabled_python_test_dependencies_do_not_require_release_data() -> Result<(), String> {
    for (file, body) in [
        (
            "pyproject.toml",
            "[project]\ndependencies=['demo==1.0.0']\n[dependency-groups]\nqa=['other==1.0.0']",
        ),
        (
            "Pipfile",
            "[packages]\ndemo='==1.0.0'\n[dev-packages]\nother='==1.0.0'",
        ),
        (
            "pyproject.toml",
            "[tool.poetry.dependencies]\ndemo='1.0.0'\n[tool.poetry.dev-dependencies]\nother='1.0.0'",
        ),
    ] {
        let groups = run(
            file,
            body,
            "{packageRules:[{matchDepTypes:['dev-dependencies','dev-packages','dependency-groups'],enabled:false}]}",
        )?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].updates.len(), 1);
        let files = BTreeMap::from([(file.into(), body.into())]);
        assert_eq!(
            publish::reconstruct(&groups[0], &files)?[file],
            body.replacen("1.0.0", "1.1.0", 1)
        );
    }
    Ok(())
}

#[test]
fn typed_planning_holds_ambiguous_and_source_specific_sections() {
    for (file, body) in [
        (
            "pyproject.toml",
            "[project]\ndependencies=['demo==1.0.0']\n[tool.uv.sources]",
        ),
        (
            "pyproject.toml",
            "[project]\ndependencies=['demo==1.0.0']\n[tool.poetry]",
        ),
        (
            "pyproject.toml",
            "[tool.poetry.dependencies]\ndemo='1.0.0'\n[[tool.poetry.source]]",
        ),
        (
            "pyproject.toml",
            "[tool.poetry.group.packageManager.dependencies]\ndemo='1.0.0'",
        ),
        (
            "pyproject.toml",
            "[project]\ndependencies=['demo==1.0.0']\n[dependency-groups]\nqa=['demo==1.0.0']",
        ),
        ("Pipfile", "[[source]]\n[packages]\ndemo='==1.0.0'"),
    ] {
        assert!(run(file, body, "{groupName:'py {{depType}}'}").is_err());
    }
}

#[test]
fn optional_poetry_dependencies_are_extras_only_in_the_runtime_table() -> Result<(), String> {
    for (section, role) in [
        ("dependencies", "extras"),
        ("dev-dependencies", "dev-dependencies"),
    ] {
        let body = format!("[tool.poetry.{section}]\ndemo={{optional=true,version='1.0.0'}}");
        let groups = run("pyproject.toml", &body, "{groupName:'py {{depType}}'}")?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, format!("py {role}"));
    }
    Ok(())
}

#[test]
fn named_poetry_roles_come_from_literal_group_keys() -> Result<(), String> {
    for (key, role) in [
        ("qa-tools", "qa-tools"),
        ("'tester'", "tester"),
        ("\"Docs\"", "Docs"),
    ] {
        let body = format!(
            "[tool.poetry.group.{key}.dependencies]\ndemo={{version='1.0.0',optional=true}}"
        );
        let config=serde_json::json!({"packageRules":[{"matchDepTypes":[role],"matchJsonata":[format!("depType='{role}'")],"groupName":"tools {{depType}}"}]}).to_string();
        let groups = run("pyproject.toml", &body, &config)?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, format!("tools {role}"));
        let files = BTreeMap::from([("pyproject.toml".into(), body.clone())]);
        assert_eq!(
            publish::reconstruct(&groups[0], &files)?["pyproject.toml"],
            body.replace("1.0.0", "1.1.0")
        );
    }
    Ok(())
}

#[test]
fn unsupported_poetry_labels_are_held_only_when_a_role_is_needed() -> Result<(), String> {
    for key in [
        "packageManager",
        r#""\u0071a""#,
        "'two words'",
        "'x.y'",
        &"x".repeat(65),
    ] {
        let body = format!("[tool.poetry.group.{key}.dependencies]\ndemo='1.0.0'");
        assert!(run("pyproject.toml", &body, "{groupName:'tools {{depType}}'}").is_err());
        assert_eq!(run("pyproject.toml", &body, "{}")?.len(), 1);
    }
    Ok(())
}
