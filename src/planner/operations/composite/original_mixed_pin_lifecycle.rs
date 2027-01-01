//! Exact original mixed pinned npm/workflow source identities, ordinary
//! lifecycle comparison only, not artifact or workflow execution.
use super::{complete_tree_candidate, groups};
use crate::{Dependency, Group, Update, planner::operations::candidates::MergeFlags};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, sync::OnceLock};

const DATA: &str = include_str!("original_mixed_pin_data.json");
const DATA_SHA: &str = "a24639c8bab966c15126ed0781c1b90fd5a8532933a26540a299a7bbb3943c57";
const INVALID: &str = "fixed original mixed pin receipt mismatch";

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
    dep_type: String,
    kind: String,
    file: String,
    ordinal: usize,
    name: String,
    current: String,
    current_version: String,
    release: Option<String>,
    target: String,
    digest: Option<String>,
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
            if points.len() != 3
                || points.iter().any(|p| {
                    p.members.len() != 10
                        || p.members.iter().filter(|m| m.manager == "npm").count() != 9
                })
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
                    && self.dep_type == "devDependencies"
                    && self.kind == "pin"
                    && self.file == "package.json"
                    && p.replace_string.is_none()
                    && p.digest.is_none()
            }
            "github-actions" => {
                self.datasource == "github-tags"
                    && self.dep_type == "action"
                    && self.kind == "pinDigest"
                    && self.file == ".github/workflows/build.yml"
                    && self.name == "actions/checkout"
                    && p.native_literal_offset.is_some()
                    && p.replace_string.as_deref() == Some(self.old_literal.as_str())
            }
            _ => false,
        };
        shape
            && p.manager == self.manager
            && p.datasource.as_deref() == Some(self.datasource.as_str())
            && p.dep_type.as_deref() == Some(self.dep_type.as_str())
            && p.kind == self.kind
            && p.file == self.file
            && p.occurrence_ordinal == Some(self.ordinal)
            && p.name.as_deref() == Some(self.name.as_str())
            && p.current_value.as_deref() == Some(self.current.as_str())
            && p.current_version.as_deref() == Some(self.current_version.as_str())
            && p.current_digest.is_none()
            && p.release == self.release
            && p.value.as_deref() == Some(self.target.as_str())
            && p.digest == self.digest
            && !p.pending
            && p.pending_versions.is_empty()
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
        // Conventional npm range→pin comparison and exact tag/digest token
        // for the action are kept in source order. Not the separate local
        // artifact receipt, not the old closed-history projection.
        let group = Group {
            name: self.name.clone(),
            updates: self
                .members
                .iter()
                .map(|m| Update {
                    dep: Dependency {
                        current: m.old_literal.clone(),
                        datasource: m.datasource.clone(),
                        file: m.file.clone(),
                        manager: m.manager.clone(),
                        name: m.name.clone(),
                    },
                    next: m.new_literal.clone(),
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
