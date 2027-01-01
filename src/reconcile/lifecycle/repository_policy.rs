//! Apply a root-only repository policy as restrictions on trusted lifecycle
//! settings. The adapter retains ownership of every real authorization.
mod condition;
use super::presets::Settings;
use crate::planner::operations::limits::lifecycle_policy;
pub(crate) use condition::remaining;
use condition::{intersect, restrict_dashboard};
use serde::Deserialize;
use sha2::{Digest, Sha256};

const INVALID: &str = "invalid or unsupported repository lifecycle policy";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    base: String,
    config: String,
    config_sha256: String,
}

impl Profile {
    pub(super) fn source_config_sha256(&self) -> &str {
        &self.config_sha256
    }

    pub(super) fn matches_merge_profile(&self, merge: &super::merge_intent::Profile) -> bool {
        merge.matches_config(&self.config, &self.config_sha256)
    }

    /// The two fixed original raw profiles and their previously reviewed
    /// expanded rule catalogs have no rebaseWhen override. An adapter must
    /// still supply the exact group source-auto observation separately.
    pub(super) fn original_source_auto_rebase(&self) -> bool {
        matches!(
            self.config_sha256.as_str(),
            "9a16a24865f516ff47967a64f5f88487c2df97275cc5fc310ac7b7c92aa6776a"
                | "a88d1e8e8b83750afa5a7bf69fb8b5cb819a47f466256966a27b085584627144"
        )
    }

    pub(super) fn restrict(&self, base: &str, trusted: &mut Settings) -> Result<(), String> {
        if self.base != base
            || self.config.len() > 1_048_576
            || format!("{:x}", Sha256::digest(self.config.as_bytes())) != self.config_sha256
        {
            return Err(INVALID.into());
        }
        let root = lifecycle_policy(&self.config).map_err(|_| INVALID)?;
        let (dashboard, approval) = restrict_dashboard(
            trusted.dashboard,
            trusted.approval,
            trusted.major,
            root.dashboard,
            root.approval,
        )
        .ok_or(INVALID)?;
        trusted.dashboard = dashboard;
        trusted.approval = approval;
        trusted.concurrent = intersect(trusted.concurrent, root.concurrent);
        trusted.hourly = intersect(trusted.hourly, root.hourly);
        Ok(())
    }
}
