//! Ordinary planned-source branch existence and admission intent.
//! This is never a real branch operation or evidence of worker success.
use crate::{Group, planner::operations::composite::original_internal_checks::Reviewed};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, sync::OnceLock};

// Fixed independent ordinary source source-limit observation.
const DATA: &str = include_str!("source_branch_capacity_data.json");
const DATA_SHA: &str = "4b3986bda5aea0148420fcaeaaad16b92a0c7fd0f93da5274ca8068eef087841";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Point {
    source_observation_sha256: String,
    source_roster_order: Vec<String>,
    groups: Vec<GroupLimit>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupLimit {
    name: String,
    branch_limit: usize,
}

fn points() -> Result<&'static [Point], &'static str> {
    static TABLE: OnceLock<Result<Vec<Point>, &'static str>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            if format!("{:x}", Sha256::digest(DATA.as_bytes())) != DATA_SHA {
                return Err("fixed branch capacity data unavailable");
            }
            let points: Vec<Point> =
                serde_json::from_str(DATA).map_err(|_| "invalid fixed branch capacity data")?;
            if points.len() != 6
                || points
                    .iter()
                    .map(|p| p.source_roster_order.len())
                    .sum::<usize>()
                    != 79
                || points.iter().map(|p| p.groups.len()).sum::<usize>() != 38
            {
                return Err("invalid fixed branch capacity scope");
            }
            Ok(points)
        })
        .as_deref()
        .map_err(|e| *e)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Observation {
    base: String,
    source_observation_sha256: String,
    complete: bool,
    ordinary_dashboard_request_absent: bool,
    branches: Vec<BranchExistence>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BranchExistence {
    source_branch: String,
    exists: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Status {
    ExistingBranch,
    OpeningFits,
    BranchLimitReached,
    Unrepresented,
    Incomplete,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Review {
    status: Status,
    source_observation_sha256: Option<String>,
    source_branch_exists: Option<bool>,
    source_branch_limit: Option<usize>,
    observed_existing_branches: Option<usize>,
    reserved_before: usize,
    new_branch_reserved: bool,
    executable: bool,
}

impl Review {
    pub(super) fn status(&self) -> Status {
        self.status
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Summary {
    status: &'static str,
    source_observation_sha256: Option<String>,
    source_branch_count: usize,
    observed_existing_branches: Option<usize>,
    reserved_new_branch_intents: usize,
    whole_repository_capacity_verified: bool,
    executable: bool,
}

pub(super) struct Scope {
    point: Option<&'static Point>,
    existing: BTreeSet<String>,
    reserved: usize,
}

impl Observation {
    pub(super) fn resolve(
        self,
        base: &str,
        snapshot_complete: bool,
        checked: Option<&Reviewed>,
    ) -> Scope {
        let unavailable = || Scope {
            point: None,
            existing: BTreeSet::new(),
            reserved: 0,
        };
        let Some(checked) = checked else {
            return unavailable();
        };
        let summary = &checked.summary;
        if !snapshot_complete
            || !self.complete
            || !self.ordinary_dashboard_request_absent
            || self.base != base
            || summary.status != "reviewed_finite_ordinary"
            || summary.source_observation_sha256.as_deref()
                != Some(self.source_observation_sha256.as_str())
        {
            return unavailable();
        }
        let Ok(points) = points() else {
            return unavailable();
        };
        let Some(point) = points
            .iter()
            .find(|p| p.source_observation_sha256 == self.source_observation_sha256)
        else {
            return unavailable();
        };
        if point.source_roster_order != summary.source_roster_order
            || self.branches.len() != summary.source_branch_count
            || self
                .branches
                .iter()
                .map(|row| row.source_branch.as_str())
                .ne(point.source_roster_order.iter().map(String::as_str))
        {
            return unavailable();
        }
        let existing = self
            .branches
            .into_iter()
            .filter(|row| row.exists)
            .map(|row| row.source_branch)
            .collect();
        Scope {
            point: Some(point),
            existing,
            reserved: 0,
        }
    }
}

impl Scope {
    pub(super) fn review(&self, group: &Group, checked: Option<&Reviewed>) -> Review {
        let point = self.point;
        let limit = point
            .filter(|_| checked.is_some_and(|reviewed| reviewed.pending_for(group).is_some()))
            .and_then(|p| {
                p.groups
                    .iter()
                    .find(|g| g.name == group.name)
                    .map(|g| g.branch_limit)
                    .or_else(|| checked.and_then(|reviewed| reviewed.extension_branch_limit(group)))
            });
        let exists = limit.map(|_| self.existing.contains(&group.name));
        let count = point.map(|_| self.existing.len());
        let status = match (point, limit, exists) {
            (None, _, _) => Status::Incomplete,
            (_, Some(_), Some(true)) => Status::ExistingBranch,
            (_, Some(limit), Some(false))
                if limit > 0 && self.existing.len().saturating_add(self.reserved) >= limit =>
            {
                Status::BranchLimitReached
            }
            (_, Some(_), Some(false)) => Status::OpeningFits,
            _ => Status::Unrepresented,
        };
        Review {
            status,
            source_observation_sha256: point.map(|p| p.source_observation_sha256.clone()),
            source_branch_exists: exists,
            source_branch_limit: limit,
            observed_existing_branches: count,
            reserved_before: self.reserved,
            new_branch_reserved: false,
            executable: false,
        }
    }
    pub(super) fn reserve(&mut self, review: &mut Review) {
        if review.status == Status::OpeningFits {
            self.reserved += 1;
            review.new_branch_reserved = true;
        }
    }
    pub(super) fn summary(&self) -> Summary {
        Summary {
            status: if self.point.is_some() {
                "reviewed_finite_ordinary"
            } else {
                "source_branch_scope_unavailable"
            },
            source_observation_sha256: self.point.map(|p| p.source_observation_sha256.clone()),
            source_branch_count: self.point.map_or(0, |p| p.source_roster_order.len()),
            observed_existing_branches: self.point.map(|_| self.existing.len()),
            reserved_new_branch_intents: self.reserved,
            whole_repository_capacity_verified: false,
            executable: false,
        }
    }
}
