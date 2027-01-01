//! Fixed source ordinary regex package-version singleton intent; no tool or
//! workflow execution is inferred from the reviewed source literal.
use super::{complete_tree_candidate, groups};
use crate::{Dependency, Group, Update, planner::operations::candidates::MergeFlags};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

const DATA: &str = include_str!("original_regex_ordinary_data.json");
const DATA_SHA: &str = "6113fad2bb853ea2425894b9d61ff747bf6a24ea74fc853de3e564d819c3e080";
const INVALID: &str = "fixed original regex package-version receipt mismatch";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Point {
    pub(super) source_observation_sha256: String,
    pub(super) name: String,
    pub(super) pending: bool,
    pub(super) branch_limit: usize,
    ordinal: usize,
    current: String,
    current_version: String,
    release: String,
    target: String,
    kind: String,
    pending_versions: Vec<String>,
    source_group_name: Option<String>,
    source_group_slug: Option<String>,
    old_literal: String,
    new_literal: String,
}

pub(super) fn points() -> Result<&'static [Point], &'static str> {
    static POINTS: OnceLock<Result<Vec<Point>, &'static str>> = OnceLock::new();
    POINTS
        .get_or_init(|| {
            if format!("{:x}", Sha256::digest(DATA.as_bytes())) != DATA_SHA {
                return Err(INVALID);
            }
            let points: Vec<Point> = serde_json::from_str(DATA).map_err(|_| INVALID)?;
            if points.len() != 4 || points.iter().filter(|p| p.pending).count() != 1 {
                return Err(INVALID);
            }
            Ok(points)
        })
        .as_deref()
        .map_err(|e| *e)
}

impl Point {
    pub(super) fn receipt(
        &self,
        rows: &[&complete_tree_candidate::Proposal],
        pending: bool,
    ) -> Result<(Group, Vec<MergeFlags>), &'static str> {
        let [p] = rows else {
            return Err(INVALID);
        };
        if pending != self.pending
            || p.manager != "regex"
            || p.datasource.as_deref() != Some("github-releases")
            || p.dep_type.is_some()
            || p.file != ".github/workflows/workflow-lint.yml"
            || p.name.as_deref() != Some("jdx/jactionlint")
            || p.occurrence_ordinal != Some(self.ordinal)
            || p.current_value.as_deref() != Some(self.current.as_str())
            || p.current_version.as_deref() != Some(self.current_version.as_str())
            || p.release.as_deref() != Some(self.release.as_str())
            || p.value.as_deref() != Some(self.target.as_str())
            || p.kind != self.kind
            || p.current_digest.is_some()
            || p.digest.is_some()
            || p.lockfile_update
            || p.pending != self.pending
            || p.pending_versions != self.pending_versions
            || p.source_group_name != self.source_group_name
            || p.source_group_slug != self.source_group_slug
            || p.replace_string.as_deref() != Some(self.old_literal.as_str())
            || p.source_minimum_group_size != 1
            || p.new_name.is_some()
            || p.new_package_name.is_some()
            || !p.source_automerge
            || p.source_platform_automerge
            || p.source_automerge_type != groups::MergeType::Pr
            || p.executable
        {
            return Err(INVALID);
        }
        // The full fixed directive literal is a comparison identity only.
        // It cannot be used to execute a tool or to authorize an artifact.
        let group = Group {
            name: self.name.clone(),
            updates: vec![Update {
                dep: Dependency {
                    current: self.old_literal.clone(),
                    datasource: "github-releases".to_owned(),
                    file: ".github/workflows/workflow-lint.yml".to_owned(),
                    manager: "regex".to_owned(),
                    name: "jdx/jactionlint".to_owned(),
                },
                next: self.new_literal.clone(),
            }],
        };
        Ok((
            group,
            vec![MergeFlags {
                automerge: true,
                platform: false,
                pr: true,
            }],
        ))
    }
}
