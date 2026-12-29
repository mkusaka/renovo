//! Contract for the checked-in offline fixture. Names here are Renovo identifiers,
//! not a claim of one-to-one parity with upstream Renovate managers.
use renovo::{Dependency, isolation, planner, providers, publish};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const MANAGERS: &[&str] = &[
    "ansible",
    "ansible-galaxy",
    "ant",
    "apm",
    "argocd",
    "asdf",
    "azure-pipelines",
    "batect",
    "bazel",
    "bazel-module",
    "bazelisk",
    "bazelversion",
    "bicep",
    "bitbucket-pipelines",
    "bitrise",
    "buildkite",
    "buildpacks",
    "bun",
    "bun-version",
    "bundler",
    "cake",
    "cargo",
    "cdnurl",
    "circleci",
    "cloudbuild",
    "cocoapods",
    "composer",
    "conan",
    "cpanfile",
    "crossplane",
    "crow",
    "deno",
    "deps-edn",
    "devbox",
    "devcontainer",
    "docker-compose",
    "dockerfile",
    "dotnet-sdk",
    "dotnet-tools",
    "droneci",
    "elm",
    "fleet",
    "flux",
    "fvm",
    "gemspec",
    "github-actions",
    "gitlabci",
    "gitlabci-include",
    "glasskube",
    "gleam",
    "go-version",
    "gomod",
    "gradle",
    "gradle-wrapper",
    "haskell-cabal",
    "helm-requirements",
    "helm-values",
    "helmfile",
    "helmsman",
    "helmv3",
    "homeassistant-manifest",
    "html",
    "jenkins",
    "jsonnet-bundler",
    "julia",
    "kotlin-script",
    "kubernetes",
    "kustomize",
    "leiningen",
    "maven",
    "maven-wrapper",
    "meteor",
    "mint",
    "mise",
    "mix",
    "nix",
    "nodenv",
    "npm",
    "nuget",
    "nvm",
    "ocb",
    "opentofu-version",
    "osgi",
    "paket",
    "pep621",
    "pep723",
    "pip-compile",
    "pip_requirements",
    "pip_setup",
    "pipenv",
    "pixi",
    "poetry",
    "pre-commit",
    "proto",
    "pub",
    "puppet",
    "pyenv",
    "quadlet",
    "rebar",
    "renovate-config",
    "ruby-version",
    "runtime-version",
    "rust-toolchain",
    "sbt",
    "sbt-version",
    "scalafmt",
    "setup-cfg",
    "smithy",
    "sveltos",
    "swift",
    "tekton",
    "terraform",
    "terraform-version",
    "terragrunt",
    "terragrunt-version",
    "tflint-plugin",
    "travis",
    "typst",
    "unity3d",
    "velaci",
    "vendir",
    "woodpecker",
    "xcodegen",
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
    // Use the synthetic page for each datasource as if fetched separately for
    // each package. This tests prefix normalization and the planner boundary.
    let pages: BTreeMap<String, serde_json::Value> =
        serde_json::from_str(include_str!("../fixtures/registry-matrix.json"))
            .map_err(|e| e.to_string())?;
    let mut normalized = BTreeMap::new();
    for key in matrix.releases.keys() {
        let (source, package) = key.split_once(':').ok_or("invalid lookup key")?;
        let page = pages.get(source).ok_or("missing registry fixture")?;
        let body = page
            .as_str()
            .map_or_else(|| page.to_string(), str::to_owned);
        normalized.insert(
            key.clone(),
            renovo::registry::releases_for(source, package, body.as_bytes())?,
        );
    }
    let (from_pages, page_warnings) =
        planner::plan_with_diagnostics(&matrix.config, &before, &normalized)?;
    assert!(page_warnings.is_empty(), "{page_warnings:?}");
    assert_eq!(from_pages, groups);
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

#[test]
fn every_reader_preserves_crlf_and_rechecks_identity() -> Result<(), String> {
    let matrix: Matrix = serde_json::from_str(include_str!("../fixtures/provider-matrix.json"))
        .map_err(|e| e.to_string())?;
    for (file, raw) in matrix.files {
        let text = raw.replace("\r\n", "\n").replace('\n', "\r\n");
        let mut deps = providers::extract(&file, &text)?;
        assert_eq!(deps.len(), 1, "{file}");
        let mut request = renovo::Update {
            dep: deps.pop().ok_or("missing dependency")?,
            next: "1.23.456".to_owned(),
        };
        let changed = providers::edit(&text, &request)?;
        assert_eq!(changed, text.replace("1.2.3", "1.23.456"), "{file}");
        assert!(providers::edit(&changed, &request).is_err(), "{file}");
        request.dep.datasource.push_str("-other");
        assert!(providers::edit(&text, &request).is_err(), "{file}");
        request.dep = providers::extract(&file, &text)?
            .pop()
            .ok_or("missing dependency")?;
        request.next = "1.4.5\nmore".into();
        assert!(providers::edit(&text, &request).is_err(), "{file}");
        // Exercise text boundaries independently of successful parsing.
        for (start, _) in text.char_indices().step_by(11) {
            let _ = providers::extract(&file, &text[..start]);
            let mut amended = text.clone();
            amended.insert(start, '例');
            let _ = providers::extract(&file, &amended);
        }
    }
    Ok(())
}
