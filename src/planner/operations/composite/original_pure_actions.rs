//! Fixed original pure GitHub Actions ordinary source receipt. Group projection
//! carries exact old/new literal values, never an executed workflow or artifact.
use super::{complete_tree_candidate, groups};
use crate::{Dependency, Group, Update, planner::operations::candidates::MergeFlags};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, sync::OnceLock};

const DATA: &str = include_str!("original_pure_actions_data.json");
const DATA_SHA: &str = "0768ea12f62e6c2971470884d8e2349be69a39c1c447cbe359083f2805f55e55";
const INVALID: &str = "fixed original Actions occurrence receipt mismatch";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Point {
    pub(super) source_observation_sha256: String,
    pub(super) name: String,
    pub(super) pending: bool,
    pub(super) branch_limit: usize,
    automerge: bool,
    platform: bool,
    pr: bool,
    members: Vec<Member>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Member {
    file: String,
    ordinal: usize,
    name: String,
    current: String,
    current_version: String,
    current_digest: Option<String>,
    release: String,
    target: String,
    digest: String,
    pending: bool,
    pending_versions: Vec<String>,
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
            if points.len() != 10 || points.iter().map(|p| p.members.len()).sum::<usize>() != 24 {
                return Err(INVALID);
            }
            Ok(points)
        })
        .as_deref()
        .map_err(|e| *e)
}

impl Member {
    fn matches(&self, p: &complete_tree_candidate::Proposal, point: &Point) -> bool {
        p.manager == "github-actions"
            && p.datasource.as_deref() == Some("github-tags")
            && p.dep_type.as_deref() == Some("action")
            && p.kind == "major"
            && p.file == self.file
            && p.name.as_deref() == Some(self.name.as_str())
            && p.current_value.as_deref() == Some(self.current.as_str())
            && p.current_version.as_deref() == Some(self.current_version.as_str())
            && p.current_digest == self.current_digest
            && p.release.as_deref() == Some(self.release.as_str())
            && p.value.as_deref() == Some(self.target.as_str())
            && p.digest.as_deref() == Some(self.digest.as_str())
            && p.pending == self.pending
            && p.pending_versions == self.pending_versions
            && p.replace_string.as_deref() == Some(self.old_literal.as_str())
            && !p.lockfile_update
            && p.new_name.is_none()
            && p.new_package_name.is_none()
            && p.source_group_name.is_none()
            && p.source_group_slug.is_none()
            && p.source_minimum_group_size == 1
            && p.source_automerge == point.automerge
            && p.source_platform_automerge == point.platform
            && (p.source_automerge_type == groups::MergeType::Pr) == point.pr
            && !p.executable
    }
}

impl Point {
    pub(super) fn receipt(
        &self,
        rows: &[&complete_tree_candidate::Proposal],
        pending: bool,
    ) -> Result<(Group, Vec<MergeFlags>), &'static str> {
        if self.pending != pending
            || rows.len() != self.members.len()
            || rows.is_empty()
            || !self.pr
        {
            return Err(INVALID);
        }
        // Exact source branch literal-step sequence, including independently
        // observed ordinals of equal repeated literals. Require distinct
        // native literal spans as well.
        if !self
            .members
            .iter()
            .zip(rows)
            .all(|(m, p)| m.matches(p, self) && p.occurrence_ordinal == Some(m.ordinal))
        {
            return Err(INVALID);
        }
        let mut observed = BTreeSet::new();
        let mut spans = BTreeSet::new();
        for p in rows {
            let ordinal = p.occurrence_ordinal.ok_or(INVALID)?;
            let position = p.native_literal_offset.ok_or(INVALID)?;
            if !observed.insert((p.file.as_str(), ordinal))
                || !spans.insert((p.file.as_str(), position))
                || !self
                    .members
                    .iter()
                    .any(|m| m.ordinal == ordinal && m.matches(p, self))
            {
                return Err(INVALID);
            }
        }
        let expected: BTreeSet<_> = self
            .members
            .iter()
            .map(|m| (m.file.as_str(), m.ordinal))
            .collect();
        if observed != expected || expected.len() != self.members.len() {
            return Err(INVALID);
        }
        let group = Group {
            name: self.name.clone(),
            updates: self
                .members
                .iter()
                .map(|m| Update {
                    // Complete source literal values preserve both tag and digest.
                    // These are ordinary lifecycle comparison identities, not edit
                    // instructions or permission to execute the workflow.
                    dep: Dependency {
                        current: m.old_literal.clone(),
                        datasource: "github-tags".to_owned(),
                        file: m.file.clone(),
                        manager: "github-actions".to_owned(),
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
                automerge: self.automerge,
                platform: self.platform,
                pr: self.pr,
            })
            .collect();
        Ok((group, flags))
    }
}
