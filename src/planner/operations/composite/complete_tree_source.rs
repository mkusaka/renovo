//! Finite original complete public tree extraction. Only the fixed tree and
//! captured blob evidence are accepted. Lookup/candidate/artifact authority is
//! never gained from extraction; the supplied-seven-file joint gate is separate.
use super::{INVALID, Profile, ReviewBasis, digest, joint_source::inventory, stable};
use crate::providers::{WorkflowLiteral, digest::matches_annotation, workflow_literals};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const TREE_FIXTURE_SHA: &str = "5717500517c612f300260b13f0786b73fec233633e99f9facb718c84a3b3a989";
const ESLINT_RULES: &str = "f2fecc2b3601c8bd9bfd5e1f73036742fe2448d4644be8bf5a7abb797c65daa2";
const PI_RULES: &str = "100a31d17da03eedd653785bb89e504c3b02375c1358403d0ff0415aa292e0f9";
const NODE_EXTRACT_VERSION: &str = r"^(?<version>\d+\.\d+\.\d+)(-\d+)?$";

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub(super) schema: u8,
    pub(super) profile: Profile,
    pub(super) workflow: Option<inventory::Workflow>,
    pub(super) project: String,
    pub(super) tree_fixture: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    schema: u8,
    scope: String,
    repositories: BTreeMap<String, Repository>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Repository {
    repository: String,
    commit: String,
    tree: String,
    truncated: bool,
    supplied_file_count: usize,
    rows: Vec<TreeRow>,
    additional_files: Vec<AdditionalFile>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TreeRow {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    mode: String,
    sha: String,
    size: Option<usize>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AdditionalFile {
    path: String,
    blob_sha: String,
    size: usize,
    sha256: String,
    content: String,
}

#[derive(Clone, Debug, Serialize)]
pub(super) struct Entry {
    pub(super) manager: &'static str,
    pub(super) file: String,
    pub(super) ordinal: usize,
    pub(super) name: String,
    pub(super) package_name: String,
    pub(super) dep_type: Option<&'static str>,
    pub(super) datasource: String,
    pub(super) current_value: Option<String>,
    pub(super) current_digest: Option<String>,
    pub(super) locked: Option<String>,
    pub(super) versioning: Option<String>,
    pub(super) extraction_skip: Option<&'static str>,
    pub(super) skip_stage: Option<&'static str>,
    pub(super) extract_version: Option<String>,
    pub(super) replace_string: Option<String>,
    pub(super) file_replace_position: Option<usize>,
    pub(super) native_literal_offset: Option<usize>,
    pub(super) lookup_eligible: bool,
    pub(super) candidate_boundary: &'static str,
    pub(super) executable: bool,
}

impl Entry {
    fn dependency(
        manager: &'static str,
        file: &str,
        ordinal: usize,
        name: &str,
        datasource: &str,
        current: Option<&str>,
    ) -> Self {
        Self {
            manager,
            file: file.into(),
            ordinal,
            name: name.into(),
            package_name: name.into(),
            dep_type: None,
            datasource: datasource.into(),
            current_value: current.map(str::to_owned),
            current_digest: None,
            locked: None,
            versioning: None,
            extraction_skip: None,
            skip_stage: None,
            extract_version: None,
            replace_string: None,
            file_replace_position: None,
            native_literal_offset: None,
            lookup_eligible: true,
            candidate_boundary: "held_complete_tree_candidate_scope_not_verified",
            executable: false,
        }
    }
    fn skipped(mut self, reason: &'static str, stage: Option<&'static str>) -> Self {
        self.extraction_skip = Some(reason);
        self.skip_stage = stage;
        self.lookup_eligible = false;
        self.candidate_boundary = "observed_source_extraction_skip";
        self
    }
}
#[derive(Debug, Serialize)]
struct ManagerMatch {
    manager: &'static str,
    ordinal: usize,
    paths: Vec<String>,
    implementation_scope: &'static str,
}
#[derive(Debug, Serialize)]
struct PackageFile {
    manager: &'static str,
    path: String,
    dependency_count: usize,
    lock_files: Vec<String>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    scope: &'static str,
    basis: ReviewBasis,
    tree_fixture_sha256: &'static str,
    pub(super) project: String,
    pub(super) commit: String,
    pub(super) tree: String,
    actual_blob_count: usize,
    captured_file_count: usize,
    manager_matches: Vec<ManagerMatch>,
    unmatched_uncaptured_paths: Vec<String>,
    pub(super) inventory: Vec<Entry>,
    package_files: Vec<PackageFile>,
    source_declaration_count: usize,
    source_lookup_eligible_count: usize,
    source_extraction_skip_count: usize,
    finite_fixed_tree_extraction_complete: bool,
    generalized_manager_discovery_complete: bool,
    full_tree_candidate_scope_complete: bool,
    actual_registry_verified: bool,
    artifact_complete: bool,
    executable: bool,
}

fn workflow_entry(file: &str, content: &str) -> Result<Vec<Entry>, String> {
    let mut actions = vec![];
    let mut literals = vec![];
    workflow_literals(content, |literal, value, span| {
        let WorkflowLiteral::Action {
            repository,
            reference,
        } = literal
        else {
            // Source extraction emits uses references first, then its
            // YAML runner and known-action inputs. The exact byte-bound
            // profiles' latter rows are produced by the second pass below,
            // independently of the generic scanner's supported inputs.
            return Ok(());
        };
        if repository != reference
            || !repository.split_once('/').is_some_and(|(owner, name)| {
                !owner.is_empty() && !name.is_empty() && !name.contains('/')
            })
        {
            return Err(INVALID.into());
        }
        let prefix = span.start.checked_sub(reference.len() + 1).ok_or(INVALID)?;
        let expected_prefix = format!("{reference}@");
        if content.get(prefix..span.start) != Some(expected_prefix.as_str()) {
            return Err(INVALID.into());
        }
        let digest_value = value.len() == 40
            && value
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase());
        let mut end = span.end;
        let tag = if digest_value {
            let tail = content
                .get(span.end..)
                .ok_or(INVALID)?
                .lines()
                .next()
                .ok_or(INVALID)?;
            let tag = tail.strip_prefix(" # ").ok_or(INVALID)?;
            if !matches_annotation(tail.trim_start_matches(' '), tag)
                || stable(tag.strip_prefix('v').ok_or(INVALID)?).is_none()
            {
                return Err(INVALID.into());
            }
            end = end.checked_add(tail.len()).ok_or(INVALID)?;
            tag
        } else {
            if value != "v1" || repository != "actions/checkout" {
                return Err(INVALID.into());
            }
            value
        };
        let mut row = Entry::dependency(
            "github-actions",
            file,
            actions.len(),
            repository,
            "github-tags",
            Some(tag),
        );
        row.dep_type = Some("action");
        row.versioning = Some("github-actions".into());
        row.current_digest = digest_value.then(|| value.to_owned());
        row.replace_string = Some(content.get(prefix..end).ok_or(INVALID)?.into());
        row.native_literal_offset = Some(span.start);
        literals.push((span, repository.to_owned()));
        actions.push(row);
        Ok(())
    })?;
    // Upstream first emits its uses-line extraction, then the YAML job
    // runner/known-input extraction in job order. These are the exact
    // observed block literals in the hash-bound original workflows.
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        let trimmed = line.trim();
        let mut row = None;
        if trimmed == "runs-on: ubuntu-latest" {
            let mut item = Entry::dependency(
                "github-actions",
                file,
                actions.len(),
                "ubuntu",
                "github-runners",
                Some("latest"),
            )
            .skipped("invalid-version", None);
            item.dep_type = Some("github-runner");
            item.replace_string = Some("ubuntu-latest".into());
            item.native_literal_offset = Some(offset + line.find("ubuntu-latest").ok_or(INVALID)?);
            row = Some(item);
        } else if trimmed == "node-version-file: .node-version" {
            let prior = literals
                .iter()
                .rfind(|(s, _)| s.start < offset)
                .ok_or(INVALID)?;
            if prior.1 != "actions/setup-node" {
                return Err(INVALID.into());
            }
            let mut item = Entry::dependency(
                "github-actions",
                file,
                actions.len(),
                "node",
                "github-releases",
                None,
            )
            .skipped("unspecified-version", Some("extract"));
            item.dep_type = Some("uses-with");
            item.package_name = "actions/node-versions".into();
            item.versioning = Some("node".into());
            item.extract_version = Some(NODE_EXTRACT_VERSION.into());
            row = Some(item);
        } else if trimmed == "version: v1.30.0" {
            let prior = literals
                .iter()
                .rfind(|(s, _)| s.start < offset)
                .ok_or(INVALID)?;
            if prior.1 != "zizmorcore/zizmor-action" {
                return Err(INVALID.into());
            }
            let mut item = Entry::dependency(
                "github-actions",
                file,
                actions.len(),
                "ghcr.io/zizmorcore/zizmor",
                "docker",
                Some("v1.30.0"),
            );
            item.dep_type = Some("uses-with");
            item.native_literal_offset = Some(offset + line.find("v1.30.0").ok_or(INVALID)?);
            row = Some(item);
        }
        if let Some(row) = row {
            actions.push(row);
        }
        offset += line.len();
    }
    Ok(actions)
}

fn regex_rows(
    profile: &Profile,
    files: &BTreeMap<String, String>,
    workflows: &[String],
    pi: bool,
) -> Result<Vec<Entry>, String> {
    if !pi {
        return Ok(vec![]);
    }
    let config: Value = json5::from_str(&profile.config).map_err(|_| INVALID)?;
    let custom = config["customManagers"].as_array().ok_or(INVALID)?;
    if custom.len() != 1 || custom[0]["customType"].as_str() != Some("regex") {
        return Err(INVALID.into());
    }
    let patterns = custom[0]["matchStrings"].as_array().ok_or(INVALID)?;
    if patterns.len() != 1 {
        return Err(INVALID.into());
    }
    let regex = regex::Regex::new(patterns[0].as_str().ok_or(INVALID)?).map_err(|_| INVALID)?;
    let mut rows = Vec::<Entry>::new();
    for file in workflows {
        let text = files.get(file).ok_or(INVALID)?;
        for c in regex.captures_iter(text) {
            let name = c.name("depName").ok_or(INVALID)?.as_str();
            let source = c.name("datasource").ok_or(INVALID)?.as_str();
            let value = c.name("currentValue").ok_or(INVALID)?;
            let matched = c.get(0).ok_or(INVALID)?;
            if name != "jdx/jactionlint"
                || source != "github-releases"
                || stable(value.as_str().strip_prefix('v').ok_or(INVALID)?).is_none()
                || c.name("registryUrl").is_some()
            {
                return Err(INVALID.into());
            }
            let mut item = Entry::dependency(
                "regex",
                file,
                rows.iter().filter(|r| r.file == *file).count(),
                name,
                source,
                Some(value.as_str()),
            );
            if let Some(name) = c.name("packageName") {
                item.package_name = name.as_str().into();
            }
            item.versioning = c.name("versioning").map(|v| v.as_str().into());
            item.extract_version = c.name("extractVersion").map(|v| v.as_str().into());
            item.replace_string = Some(matched.as_str().into());
            item.native_literal_offset = Some(value.start());
            rows.push(item);
        }
    }
    Ok(rows)
}

fn matcher(
    manager: &'static str,
    ordinal: usize,
    paths: Vec<String>,
    implemented: bool,
) -> ManagerMatch {
    ManagerMatch {
        manager,
        ordinal,
        paths,
        implementation_scope: if implemented {
            "finite_fixed_tree_selector_and_extraction"
        } else {
            "pinned_source_zero_declaration_boundary_general_manager_unverified"
        },
    }
}

pub fn inspect(request: Request) -> Result<Report, String> {
    Ok(inspect_with_files(request)?.0)
}

/// Return the independently validated original file bytes for an internal
/// artifact stage. They are never accepted as a serialized candidate report.
pub(super) fn inspect_with_files(
    request: Request,
) -> Result<(Report, BTreeMap<String, String>), String> {
    if request.schema != 1
        || request.tree_fixture.len() > super::MAX_TEXT
        || digest(&request.tree_fixture) != TREE_FIXTURE_SHA
    {
        return Err(INVALID.into());
    }
    let pi = match request.project.as_str() {
        "eslint-plugin-with-tsc-error" if request.profile.basis.rules_sha256 == ESLINT_RULES => {
            false
        }
        "pi-speed-mode" if request.profile.basis.rules_sha256 == PI_RULES => true,
        _ => return Err(INVALID.into()),
    };
    let mut fixture: Fixture = serde_json::from_str(&request.tree_fixture).map_err(|_| INVALID)?;
    if fixture.schema != 1
        || fixture.scope
            != "exact public pinned tree metadata and selected additional dependency-related file contents; not exhaustive manager extraction"
        || fixture.repositories.len() != 2
    {
        return Err(INVALID.into());
    }
    let repo = fixture
        .repositories
        .remove(&request.project)
        .ok_or(INVALID)?;
    if repo.truncated
        || repo.repository != format!("mkusaka/{}", request.project)
        || repo.supplied_file_count != if pi { 4 } else { 3 }
        || repo.additional_files.len() != 6
    {
        return Err(INVALID.into());
    }
    let supplied = inventory::extract(&request.profile, request.workflow.as_ref())
        .map_err(|_| "invalid complete-tree supplied-root inventory")?;
    let mut files = BTreeMap::from([
        ("package.json".to_owned(), request.profile.manifest.clone()),
        ("renovate.json5".to_owned(), request.profile.config.clone()),
        (
            request.profile.basis.lock_path.clone(),
            request.profile.lock.clone(),
        ),
    ]);
    if let Some(w) = request.workflow.as_ref() {
        files.insert(w.path.clone(), w.contents.clone());
    }
    let mut blobs = BTreeMap::new();
    let mut tree_paths = BTreeSet::new();
    for row in &repo.rows {
        if row.path.is_empty() || !tree_paths.insert(row.path.clone()) {
            return Err(INVALID.into());
        }
        match (row.kind.as_str(), row.mode.as_str(), row.size) {
            ("blob", "100644", Some(_)) => {
                blobs.insert(row.path.clone(), row);
            }
            ("tree", "040000", None) => {}
            _ => return Err(INVALID.into()),
        }
    }
    if blobs.len() != 20 {
        return Err(INVALID.into());
    }
    for extra in repo.additional_files {
        let row = blobs.get(&extra.path).ok_or(INVALID)?;
        if row.sha != extra.blob_sha
            || row.size != Some(extra.size)
            || extra.content.len() != extra.size
            || digest(&extra.content) != extra.sha256
            || files.insert(extra.path, extra.content).is_some()
        {
            return Err(INVALID.into());
        }
    }
    for (path, text) in &files {
        if blobs.get(path).and_then(|r| r.size) != Some(text.len()) {
            return Err(INVALID.into());
        }
    }
    let workflows = blobs
        .keys()
        .filter(|p| p.starts_with(".github/workflows/") && p.ends_with(".yml"))
        .cloned()
        .collect::<Vec<_>>();
    let root_npm = if pi {
        vec!["package.json".into(), "pnpm-workspace.yaml".into()]
    } else {
        vec!["package.json".into()]
    };
    let mut matches = vec![
        matcher("bun", 0, vec!["package.json".into()], false),
        matcher("github-actions", 0, workflows.clone(), true),
        matcher("nodenv", 0, vec![".node-version".into()], true),
        matcher("npm", 0, root_npm, true),
        matcher("renovate-config", 0, vec!["renovate.json5".into()], false),
        matcher("regex", 0, vec!["tsconfig.json".into()], false),
        matcher("regex", 1, vec!["tsconfig.json".into()], false),
    ];
    if pi {
        matches.push(matcher("regex", 3, workflows.clone(), true));
    }
    matches.push(matcher("jsonata", 0, workflows.clone(), false));
    if matches
        .iter()
        .flat_map(|m| &m.paths)
        .any(|p| !files.contains_key(p))
    {
        return Err(INVALID.into());
    }
    let mut rows = vec![];
    let mut package_files = vec![];
    for path in &workflows {
        let extracted = workflow_entry(path, files.get(path).ok_or(INVALID)?)
            .map_err(|_| "invalid complete-tree workflow occurrence extraction")?;
        package_files.push(PackageFile {
            manager: "github-actions",
            path: path.clone(),
            dependency_count: extracted.len(),
            lock_files: vec![],
        });
        rows.extend(extracted);
    }
    let node_file = files.get(".node-version").ok_or(INVALID)?;
    let node = crate::providers::extract(".node-version", node_file)
        .map_err(|_| "invalid complete-tree nodenv extraction")?;
    let [node] = node.as_slice() else {
        return Err(INVALID.into());
    };
    if node.manager != "nodenv"
        || node.name != "node"
        || node.datasource != "node-version"
        || stable(&node.current).is_none()
    {
        return Err(INVALID.into());
    }
    let mut row = Entry::dependency(
        "nodenv",
        ".node-version",
        0,
        "node",
        "node-version",
        Some(&node.current),
    );
    row.native_literal_offset = Some(node_file.find(&node.current).ok_or(INVALID)?);
    rows.push(row);
    package_files.push(PackageFile {
        manager: "nodenv",
        path: ".node-version".into(),
        dependency_count: 1,
        lock_files: vec![],
    });
    let mut npm = vec![];
    for item in supplied.into_iter().filter(|r| r.manager == "npm") {
        let mut row = Entry::dependency(
            "npm",
            "package.json",
            npm.len(),
            &item.name,
            item.datasource,
            item.current_value.as_deref(),
        );
        row.dep_type = Some(item.dep_type);
        row.locked = item.locked;
        npm.push(row);
    }
    let lock = request.profile.basis.lock_path.clone();
    package_files.push(PackageFile {
        manager: "npm",
        path: "package.json".into(),
        dependency_count: npm.len(),
        lock_files: vec![lock.clone()],
    });
    rows.extend(npm);
    if pi {
        let workspace = files.get("pnpm-workspace.yaml").ok_or(INVALID)?;
        if !crate::providers::extract("pnpm-workspace.yaml", workspace)?.is_empty() {
            return Err(INVALID.into());
        }
        package_files.push(PackageFile {
            manager: "npm",
            path: "pnpm-workspace.yaml".into(),
            dependency_count: 0,
            lock_files: vec![lock],
        });
    }
    let regex = regex_rows(&request.profile, &files, &workflows, pi)
        .map_err(|_| "invalid complete-tree regex extraction")?;
    for path in &workflows {
        let count = regex.iter().filter(|r| r.file == *path).count();
        if count > 0 {
            package_files.push(PackageFile {
                manager: "regex",
                path: path.clone(),
                dependency_count: count,
                lock_files: vec![],
            });
        }
    }
    rows.extend(regex);
    let eligible = rows.iter().filter(|r| r.lookup_eligible).count();
    let skip = rows.iter().filter(|r| r.extraction_skip.is_some()).count();
    let expected = if pi { (30, 22, 8) } else { (20, 19, 1) };
    if (rows.len(), eligible, skip) != expected {
        return Err("invalid complete-tree source declaration count".into());
    }
    let unmatched_uncaptured_paths = blobs
        .keys()
        .filter(|p| !files.contains_key(*p) && !matches.iter().any(|m| m.paths.contains(*p)))
        .cloned()
        .collect();
    Ok((
        Report {
            schema: 1,
            scope: "original_fixed_complete_tree_extraction",
            basis: request.profile.basis,
            tree_fixture_sha256: TREE_FIXTURE_SHA,
            project: request.project,
            commit: repo.commit,
            tree: repo.tree,
            actual_blob_count: blobs.len(),
            captured_file_count: files.len(),
            manager_matches: matches,
            unmatched_uncaptured_paths,
            source_declaration_count: rows.len(),
            source_lookup_eligible_count: eligible,
            source_extraction_skip_count: skip,
            inventory: rows,
            package_files,
            finite_fixed_tree_extraction_complete: true,
            generalized_manager_discovery_complete: false,
            full_tree_candidate_scope_complete: false,
            actual_registry_verified: false,
            artifact_complete: false,
            executable: false,
        },
        files,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_occurrences_are_not_deduplicated_and_runner_skip_follows() {
        let text = "name: CI\njobs:\n  check:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v1\n      - uses: actions/checkout@v1\n";
        let rows = workflow_entry(".github/workflows/build.yml", text).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows.iter().map(|r| r.ordinal).collect::<Vec<_>>(),
            [0, 1, 2]
        );
        assert_eq!(rows[0].name, rows[1].name);
        assert_eq!(rows[0].current_value, rows[1].current_value);
        assert_ne!(rows[0].native_literal_offset, rows[1].native_literal_offset);
        assert_eq!(
            rows[0].replace_string.as_deref(),
            Some("actions/checkout@v1")
        );
        assert_eq!(rows[2].extraction_skip, Some("invalid-version"));
        assert!(!rows[2].lookup_eligible);
        assert!(
            rows.iter()
                .all(|r| r.file_replace_position.is_none() && !r.executable)
        );
    }

    #[test]
    fn source_known_docker_input_cannot_attach_to_another_action() {
        let text = "name: CI\njobs:\n  check:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v1\n        with:\n          version: v1.30.0\n";
        assert!(workflow_entry(".github/workflows/build.yml", text).is_err());
    }
}
