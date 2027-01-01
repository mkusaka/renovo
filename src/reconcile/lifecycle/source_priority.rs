//! Measured ordinary source processing order for the existing sealed source
//! candidate review. A priority is never an approval or execution permission.
use crate::planner::operations::composite::original_internal_checks::Reviewed;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::OnceLock,
};

// Populated only from the independently observed pinned ordinary source sort.
const DATA: &str = include_str!("source_priority_data.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Point {
    source_observation_sha256: String,
    source_roster_order: Vec<String>,
    order: Vec<String>,
}

fn points() -> Result<&'static [Point], &'static str> {
    static POINTS: OnceLock<Result<Vec<Point>, &'static str>> = OnceLock::new();
    POINTS
        .get_or_init(|| {
            let points: Vec<Point> =
                serde_json::from_str(DATA).map_err(|_| "invalid source priority data")?;
            let mut seals = BTreeSet::new();
            for point in &points {
                let before: BTreeSet<_> = point.source_roster_order.iter().collect();
                let after: BTreeSet<_> = point.order.iter().collect();
                if !seals.insert(&point.source_observation_sha256)
                    || before.len() != point.source_roster_order.len()
                    || after.len() != point.order.len()
                    || before != after
                {
                    return Err("invalid source priority roster");
                }
            }
            if points.len() != 6 {
                return Err("invalid source priority scope");
            }
            Ok(points)
        })
        .as_deref()
        .map_err(|error| *error)
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Review {
    source_observation_sha256: String,
    source_branch_count: usize,
    ordered_desired_groups: Vec<String>,
    whole_repository_quota_verified: bool,
}

impl Review {
    pub(super) fn order(&self) -> &[String] {
        &self.ordered_desired_groups
    }
}

/// The typed candidate review already validates the fixed raw input, complete
/// roster and exact member identities. Missing/unrepresented members keep
/// their existing lifecycle holds. Never replace caller supplied priority.
pub(super) fn review(
    checked: &Reviewed,
    desired_names: &BTreeMap<&str, &crate::Group>,
) -> Result<Option<Review>, &'static str> {
    let summary = &checked.summary;
    if summary.status != "reviewed_finite_ordinary" {
        return Ok(None);
    }
    let seal = summary
        .source_observation_sha256
        .as_ref()
        .ok_or("missing source priority observation")?;
    let point = points()?
        .iter()
        .find(|point| &point.source_observation_sha256 == seal)
        .ok_or("unrepresented source priority observation")?;
    if point.source_roster_order != summary.source_roster_order
        || point.order.len() != summary.source_branch_count
    {
        return Err("source priority roster differs from reviewed source");
    }
    let mut ordered_desired_groups: Vec<_> = point
        .order
        .iter()
        .filter(|name| desired_names.contains_key(name.as_str()))
        .cloned()
        .collect();
    // Off-roster desired names cannot consume quota: the existing exact
    // source internal-check projection holds them. Preserve them as rows.
    let roster: BTreeSet<_> = point.order.iter().map(String::as_str).collect();
    ordered_desired_groups.extend(
        desired_names
            .keys()
            .filter(|name| !roster.contains(**name))
            .map(|name| (*name).to_string()),
    );
    Ok(Some(Review {
        source_observation_sha256: seal.clone(),
        source_branch_count: point.order.len(),
        ordered_desired_groups,
        whole_repository_quota_verified: false,
    }))
}
