//! Exact fixed source identities for remaining ordinary literal-complete
//! compare-only groups. Candidate image digest is not the tag-only file edit.
use super::{complete_tree_candidate, groups};
use crate::{Dependency, Group, Update, planner::operations::candidates::MergeFlags};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, sync::OnceLock};
const DATA: &str = include_str!("original_remaining_ordinary_data.json");
const DATA_SHA: &str = "3fd82ba70b56ffa964656ae1f578a816a53ed7b62b4029dcd626b4f7717bea47";
const INVALID: &str = "fixed remaining ordinary source receipt mismatch";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Point {
    pub(super) source_observation_sha256: String,
    pub(super) name: String,
    pub(super) pending: bool,
    pub(super) boundary: String,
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
    current_digest: Option<String>,
    release: String,
    target: String,
    digest: Option<String>,
    pending: bool,
    pending_versions: Vec<String>,
    source_is_bump: bool,
    source_group_name: Option<String>,
    source_group_slug: Option<String>,
    replace_string: Option<String>,
    current_identity: String,
    next_identity: String,
    literal_target: String,
}

pub(super) fn points() -> Result<&'static [Point], &'static str> {
    static POINTS: OnceLock<Result<Vec<Point>, &'static str>> = OnceLock::new();
    POINTS
        .get_or_init(|| {
            if format!("{:x}", Sha256::digest(DATA.as_bytes())) != DATA_SHA {
                return Err(INVALID);
            }
            let pts: Vec<Point> = serde_json::from_str(DATA).map_err(|_| INVALID)?;
            if pts.len() != 5
                || pts.iter().map(|p| p.members.len()).sum::<usize>() != 25
                || pts.iter().filter(|p| p.pending).count() != 1
            {
                return Err(INVALID);
            }
            Ok(pts)
        })
        .as_deref()
        .map_err(|e| *e)
}

impl Member {
    fn matches(&self, p: &complete_tree_candidate::Proposal) -> bool {
        let shape = match self.datasource.as_str() {
            "github-tags" => {
                self.manager == "github-actions"
                    && self.dep_type == "action"
                    && matches!(self.kind.as_str(), "minor" | "patch")
                    && p.native_literal_offset.is_some()
                    && self.replace_string.as_deref() == Some(self.current_identity.as_str())
                    && self.digest.as_ref().is_some_and(|d| {
                        self.next_identity == format!("{}@{} # {}", self.name, d, self.target)
                    })
                    && self.next_identity == self.literal_target
            }
            "docker" => {
                self.manager == "github-actions"
                    && self.dep_type == "uses-with"
                    && self.name == "ghcr.io/zizmorcore/zizmor"
                    && matches!(self.kind.as_str(), "major" | "minor")
                    && self.current_digest.is_none()
                    && self.replace_string.is_none()
                    && self.current_identity == self.current
                    && self
                        .digest
                        .as_ref()
                        .is_some_and(|d| self.next_identity == format!("{}@{}", self.target, d))
                    && self.literal_target == format!("version: {}", self.target)
            }
            "node-version" => {
                self.manager == "npm"
                    && self.dep_type == "engines"
                    && self.name == "node"
                    && self.file == "package.json"
                    && self.kind == "minor"
                    && self.current_digest.is_none()
                    && self.digest.is_none()
                    && self.replace_string.is_none()
                    && self.current_identity == self.current
                    && self.next_identity == self.target
                    && self.literal_target == self.target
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
            && p.current_digest == self.current_digest
            && p.release.as_deref() == Some(self.release.as_str())
            && p.value.as_deref() == Some(self.target.as_str())
            && p.digest == self.digest
            && p.pending == self.pending
            && p.pending_versions == self.pending_versions
            && p.source_is_bump == self.source_is_bump
            && p.replace_string == self.replace_string
            && !p.lockfile_update
            && p.new_name.is_none()
            && p.new_package_name.is_none()
            && p.source_group_name == self.source_group_name
            && p.source_group_slug == self.source_group_slug
            && p.source_minimum_group_size == 1
            && p.source_automerge
            && !p.source_platform_automerge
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
        if pending != self.pending
            || rows.len() != self.members.len()
            || rows.is_empty()
            || !self.members.iter().zip(rows).all(|(m, p)| m.matches(p))
        {
            return Err(INVALID);
        }
        // Full ordered source occurrence; duplicate action literals in the
        // same file have distinct independently observed ordinals/spans.
        let ids: BTreeSet<_> = self
            .members
            .iter()
            .map(|m| (m.manager.as_str(), m.file.as_str(), m.ordinal))
            .collect();
        let spans: BTreeSet<_> = rows
            .iter()
            .filter(|p| p.datasource.as_deref() == Some("github-tags"))
            .filter_map(|p| p.native_literal_offset.map(|off| (p.file.as_str(), off)))
            .collect();
        if ids.len() != self.members.len()
            || spans.len()
                != self
                    .members
                    .iter()
                    .filter(|m| m.datasource == "github-tags")
                    .count()
        {
            return Err(INVALID);
        }
        let group = Group {
            name: self.name.clone(),
            updates: self
                .members
                .iter()
                .map(|m| Update {
                    dep: Dependency {
                        current: m.current_identity.clone(),
                        datasource: m.datasource.clone(),
                        file: m.file.clone(),
                        manager: m.manager.clone(),
                        name: m.name.clone(),
                    },
                    next: m.next_identity.clone(),
                })
                .collect(),
        };
        let flags = self
            .members
            .iter()
            .map(|_| MergeFlags {
                automerge: true,
                platform: false,
                pr: true,
            })
            .collect();
        Ok((group, flags))
    }
}
