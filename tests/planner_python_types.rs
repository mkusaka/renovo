//! Python package roles and holds based on original TOML declarations.
use renovo::{Group, planner::plan_with_files, providers, publish};
use std::collections::BTreeMap;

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
            "[tool.poetry.group.qa.dependencies]\ndemo='1.0.0'",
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
