//! Fixed source packageManager singleton ordinary intent. Whole runtime/tool
//! graph and actual lock artifact remain separate, not inferred from a literal.
use super::{complete_tree_candidate, groups};
use crate::{Dependency, Group, Update, planner::operations::candidates::MergeFlags};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

const DATA: &str = include_str!("original_package_manager_data.json");
const DATA_SHA: &str = "2c1acc9f4b7fd439c49df4b3d3c0805c2c7c8cf7aeaeff5df88455bb33218571";
const INVALID: &str = "fixed original packageManager receipt mismatch";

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
            || p.manager != "npm"
            || p.datasource.as_deref() != Some("npm")
            || p.dep_type.as_deref() != Some("packageManager")
            || p.file != "package.json"
            || p.name.as_deref() != Some("pnpm")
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
            || p.source_group_name.is_some()
            || p.source_group_slug.is_some()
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
        // The exact raw packageManager field distinguishes it from a package
        // named pnpm in a dependency section. A comparison identity only.
        let group = Group {
            name: self.name.clone(),
            updates: vec![Update {
                dep: Dependency {
                    current: self.old_literal.clone(),
                    datasource: "npm".to_owned(),
                    file: "package.json".to_owned(),
                    manager: "npm".to_owned(),
                    name: "pnpm".to_owned(),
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
