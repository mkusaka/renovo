//! Exact original mixed npm/nodenv ordinary non-major source identities.
//! No tool runtime or lock artifact is inferred.
use super::{complete_tree_candidate, groups};
use crate::{Dependency, Group, Update, planner::operations::candidates::MergeFlags};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, sync::OnceLock};

const DATA: &str = include_str!("original_mixed_app_node_data.json");
const DATA_SHA: &str = "d816b77cbb4ab3864d754d32ec9327b7b840d9346ee2cdeeb4fa2eb5f969b130";
const INVALID: &str = "fixed original mixed application/Node receipt mismatch";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Point {
    pub(super) source_observation_sha256: String,
    pub(super) name: String,
    pub(super) branch_limit: usize,
    members: Vec<Member>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Member {
    manager: String,
    datasource: String,
    dep_type: Option<String>,
    kind: String,
    file: String,
    ordinal: usize,
    name: String,
    current: String,
    current_version: String,
    release: String,
    target: String,
    pending_versions: Vec<String>,
    source_is_bump: bool,
    source_group_name: Option<String>,
    source_group_slug: Option<String>,
}

pub(super) fn points() -> Result<&'static [Point], &'static str> {
    static POINTS: OnceLock<Result<Vec<Point>, &'static str>> = OnceLock::new();
    POINTS
        .get_or_init(|| {
            if format!("{:x}", Sha256::digest(DATA.as_bytes())) != DATA_SHA {
                return Err(INVALID);
            }
            let points: Vec<Point> = serde_json::from_str(DATA).map_err(|_| INVALID)?;
            if points.len() != 2
                || points.iter().map(|p| p.members.len()).sum::<usize>() != 8
                || points
                    .iter()
                    .any(|p| p.members.iter().filter(|m| m.manager == "nodenv").count() != 1)
            {
                return Err(INVALID);
            }
            Ok(points)
        })
        .as_deref()
        .map_err(|e| *e)
}

impl Member {
    fn matches(&self, p: &complete_tree_candidate::Proposal) -> bool {
        let shape = match self.manager.as_str() {
            "npm" => {
                self.datasource == "npm"
                    && matches!(
                        self.dep_type.as_deref(),
                        Some("dependencies" | "devDependencies")
                    )
                    && matches!(self.kind.as_str(), "minor" | "patch")
                    && self.file == "package.json"
            }
            "nodenv" => {
                self.datasource == "node-version"
                    && self.dep_type.is_none()
                    && self.kind == "minor"
                    && self.file == ".node-version"
                    && self.name == "node"
            }
            _ => false,
        };
        shape
            && p.manager == self.manager
            && p.datasource.as_deref() == Some(self.datasource.as_str())
            && p.dep_type == self.dep_type
            && p.kind == self.kind
            && p.file == self.file
            && p.occurrence_ordinal == Some(self.ordinal)
            && p.name.as_deref() == Some(self.name.as_str())
            && p.current_value.as_deref() == Some(self.current.as_str())
            && p.current_version.as_deref() == Some(self.current_version.as_str())
            && p.current_digest.is_none()
            && p.release.as_deref() == Some(self.release.as_str())
            && p.value.as_deref() == Some(self.target.as_str())
            && p.digest.is_none()
            && !p.pending
            && p.pending_versions == self.pending_versions
            && p.source_is_bump == self.source_is_bump
            && p.replace_string.is_none()
            && !p.lockfile_update
            && p.new_name.is_none()
            && p.new_package_name.is_none()
            && p.source_group_name == self.source_group_name
            && p.source_group_slug == self.source_group_slug
            && p.source_minimum_group_size == 1
            && !p.source_automerge
            && p.source_platform_automerge
            && p.source_automerge_type == groups::MergeType::Pr
            && !p.executable
    }
}
impl Point {
    pub(super) fn receipt(
        &self,
        rows: &[&complete_tree_candidate::Proposal],
        pending: bool,
    ) -> Result<(Group, Vec<MergeFlags>), &'static str> {
        if pending
            || rows.len() != self.members.len()
            || !self.members.iter().zip(rows).all(|(m, p)| m.matches(p))
        {
            return Err(INVALID);
        }
        let identities: BTreeSet<_> = self
            .members
            .iter()
            .map(|m| (m.manager.as_str(), m.file.as_str(), m.ordinal))
            .collect();
        if identities.len() != self.members.len() {
            return Err(INVALID);
        }
        // Exact ordered retained npm literal ranges and nodenv literal.
        // A source comparison only, not a runtime/lock artifact.
        let group = Group {
            name: self.name.clone(),
            updates: self
                .members
                .iter()
                .map(|m| Update {
                    dep: Dependency {
                        current: m.current.clone(),
                        datasource: m.datasource.clone(),
                        file: m.file.clone(),
                        manager: m.manager.clone(),
                        name: m.name.clone(),
                    },
                    next: m.target.clone(),
                })
                .collect(),
        };
        let flags = self
            .members
            .iter()
            .map(|_| MergeFlags {
                automerge: false,
                platform: true,
                pr: true,
            })
            .collect();
        Ok((group, flags))
    }
}
