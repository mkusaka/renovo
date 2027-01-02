//! Ordinary original app Group internal release-check intent based only on
//! the existing sealed complete-tree candidate result for the same source
//! observation. Pending facts never become authorization or artifact work.
use crate::{
    Group,
    planner::operations::composite::{complete_tree_candidate, original_internal_checks},
};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Observation {
    candidate_request: complete_tree_candidate::Request,
    expected_observation_sha256: String,
    complete: bool,
    ordinary_unpend_request_absent: bool,
    #[serde(default)]
    include_original_singleton_nodenv: bool,
    #[serde(default)]
    include_original_pure_actions: bool,
    #[serde(default)]
    include_original_mixed_pin: bool,
    #[serde(default)]
    include_original_package_manager: bool,
    #[serde(default)]
    include_original_regex_ordinary: bool,
    #[serde(default)]
    include_original_mixed_app_node: bool,
    #[serde(default)]
    include_original_remaining_ordinary: bool,
    #[serde(default)]
    include_original_maintenance_facts: bool,
    #[serde(default)]
    include_original_held_literal_facts: bool,
    #[serde(default)]
    include_original_branch_presentation: bool,
    #[serde(default)]
    include_original_pr_pure_sections: bool,
}

impl Observation {
    pub(super) fn resolve(
        self,
        base: &str,
        config_sha: Option<&str>,
        snapshot_complete: bool,
    ) -> original_internal_checks::Reviewed {
        if !snapshot_complete || !self.complete || !self.ordinary_unpend_request_absent {
            return original_internal_checks::Reviewed::unavailable(
                "ordinary_internal_check_scope_incomplete",
            );
        }
        let Some(config_sha) = config_sha else {
            return original_internal_checks::Reviewed::unavailable(
                "source_candidate_scope_unavailable",
            );
        };
        original_internal_checks::review(
            self.candidate_request,
            base,
            config_sha,
            &self.expected_observation_sha256,
            original_internal_checks::Extensions {
                singleton_nodenv: self.include_original_singleton_nodenv,
                pure_actions: self.include_original_pure_actions,
                mixed_pin: self.include_original_mixed_pin,
                package_manager: self.include_original_package_manager,
                regex_ordinary: self.include_original_regex_ordinary,
                mixed_app_node: self.include_original_mixed_app_node,
                remaining_ordinary: self.include_original_remaining_ordinary,
                maintenance_facts: self.include_original_maintenance_facts,
                held_literal_facts: self.include_original_held_literal_facts,
                presentation: self.include_original_branch_presentation,
                pure_pr_sections: self.include_original_pr_pure_sections,
            },
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Status {
    Ready,
    Pending,
    Unrepresented,
    Incomplete,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Review {
    status: Status,
    source_observation_sha256: Option<String>,
    source_pending: Option<bool>,
    executable: bool,
}

impl Review {
    pub(super) fn for_group(checked: &original_internal_checks::Reviewed, group: &Group) -> Self {
        let pending = checked.pending_for(group);
        let status = match pending {
            Some(true) => Status::Pending,
            Some(false) => Status::Ready,
            None if checked.summary.status == "reviewed_finite_ordinary" => Status::Unrepresented,
            None => Status::Incomplete,
        };
        Self {
            status,
            source_observation_sha256: checked.summary.source_observation_sha256.clone(),
            source_pending: pending,
            executable: false,
        }
    }
    pub(super) fn status(&self) -> Status {
        self.status
    }
}
