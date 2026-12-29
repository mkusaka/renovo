//! Contract for the checked-in offline fixture. Names here are Renovo identifiers,
//! not a claim of one-to-one parity with upstream Renovate managers.
use renovo::{Dependency, isolation, planner, providers, publish};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const MANAGERS: &[&str] = &[
    "asdf",
    "bazel-module",
    "bazelversion",
    "bundler",
    "cargo",
    "circleci",
    "cocoapods",
    "composer",
    "conan",
    "deno",
    "docker-compose",
    "dockerfile",
    "dotnet-sdk",
    "dotnet-tools",
    "droneci",
    "gemspec",
    "github-actions",
    "gitlabci",
    "go-version",
    "gomod",
    "gradle",
    "gradle-wrapper",
    "helmv3",
    "kubernetes",
    "kustomize",
    "maven",
    "mise",
    "mix",
    "nodenv",
    "npm",
    "nuget",
    "nvm",
    "opentofu-version",
    "pep621",
    "pip_requirements",
    "pipenv",
    "poetry",
    "pre-commit",
    "pub",
    "pyenv",
    "ruby-version",
    "rust-toolchain",
    "sbt",
    "sbt-version",
    "swift",
    "terraform",
    "terraform-version",
    "terragrunt-version",
    "unity3d",
    "woodpecker",
];

#[derive(Deserialize)]
struct Matrix {
    files: BTreeMap<String, String>,
    config: String,
    releases: BTreeMap<String, Vec<String>>,
}

fn read(files: &BTreeMap<String, String>) -> Result<Vec<Dependency>, String> {
    let mut all = Vec::new();
    for (file, content) in files {
        let deps = providers::extract(file, content)?;
        assert_eq!(deps.len(), 1, "{file} should have exactly one pin");
        all.extend(deps);
    }
    assert_eq!(all.len(), MANAGERS.len());
    assert_eq!(
        all.iter()
            .map(|dep| dep.manager.as_str())
            .collect::<BTreeSet<_>>(),
        MANAGERS.iter().copied().collect()
    );
    Ok(all)
}

#[test]
fn complete_matrix_one_group_isolated_jobs_and_verified_edit() -> Result<(), String> {
    let matrix: Matrix = serde_json::from_str(include_str!("../fixtures/provider-matrix.json"))
        .map_err(|e| e.to_string())?;
    let before = read(&matrix.files)?;
    let (groups, warnings) =
        planner::plan_with_diagnostics(&matrix.config, &before, &matrix.releases)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    let [group] = groups.as_slice() else {
        return Err("expected one matrix group".into());
    };
    assert_eq!(group.name, "matrix");
    assert_eq!(group.updates.len(), MANAGERS.len());
    let jobs = isolation::jobs(group)?;
    assert_eq!(jobs.len(), MANAGERS.len());
    for job in jobs {
        assert_eq!(job.updates.len(), 1);
        assert_eq!(job.manager, job.updates[0].dep.manager);
    }
    let expected: BTreeMap<_, _> = matrix
        .files
        .iter()
        .map(|(path, content)| (path.clone(), content.replace("1.2.3", "1.4.5")))
        .collect();
    let patch = publish::reconstruct(group, &matrix.files)?;
    assert_eq!(patch, expected);
    assert!(publish::reconstruct(group, &patch).is_err());
    let after = read(&patch)?;
    for (mut old, new) in before.into_iter().zip(&after) {
        old.current = old.current.replace("1.2.3", "1.4.5");
        assert_eq!(&old, new);
        assert!(new.current.ends_with("1.4.5"));
    }
    let (again, warnings) =
        planner::plan_with_diagnostics(&matrix.config, &after, &matrix.releases)?;
    assert!(again.is_empty() && warnings.is_empty());
    Ok(())
}
