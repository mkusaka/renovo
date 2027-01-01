//! Ordinary manually requested rebase intent for explicitly scoped original
//! checked PR observations. No label deletion, SCM rebase, PR update or
//! inferred permission. The fixed source request precedence is separate
//! from the existing source-auto effective rebase calculation.
use super::{source_closed_history, source_stop_updating};
use crate::Group;
use crate::planner::operations::composite::original_internal_checks::Reviewed;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Observation {
    number: u64,
    head: String,
    base: String,
    source_observation_sha256: String,
    source_presentation_sha256: String,
    target_branch: String,
    complete: bool,
    title: Option<String>,
    labels: Option<Vec<String>>,
    rebase_checkbox: Option<bool>,
    branch_exists: Option<bool>,
    pr_open: Option<bool>,
    target_branch_unchanged: Option<bool>,
    internal_checks_satisfied: Option<bool>,
    schedule_allows_update: Option<bool>,
    commit_quota_available: Option<bool>,
    dashboard_request_absent: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Signal {
    Title,
    Label,
    Checkbox,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Status {
    ScopeUnavailable,
    ObservationIncomplete,
    NoRequest,
    PendingOrModified,
    ApprovalRequired,
    StopUpdating,
    PreconditionsHeld,
    Ready,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Review {
    status: Status,
    signal: Option<Signal>,
    source_user_rebase_requested: Option<bool>,
    label_removed: bool,
    executable: bool,
}

impl Review {
    fn new(status: Status, signal: Option<Signal>) -> Self {
        Self {
            status,
            signal,
            source_user_rebase_requested: signal.map(|signal| signal != Signal::None),
            label_removed: false,
            executable: false,
        }
    }

    pub(super) fn status(&self) -> Status {
        self.status
    }
}

#[derive(Clone, Copy)]
pub(super) struct CheckedPr<'a> {
    pub(super) number: u64,
    pub(super) head: &'a str,
    pub(super) base: &'a str,
    pub(super) pending_or_modified: bool,
    pub(super) needs_approval: bool,
}

impl Observation {
    pub(super) fn has_stop_label(&self) -> bool {
        self.labels
            .as_deref()
            .unwrap_or_default()
            .iter()
            .any(|label| label == "stop-updating")
    }

    pub(super) fn stop_review(
        &self,
        checked: source_stop_updating::CheckedPr<'_>,
        group: &Group,
        typed: Option<&Reviewed>,
    ) -> source_stop_updating::Review {
        source_stop_updating::review(
            source_stop_updating::Facts {
                number: self.number,
                head: &self.head,
                base: &self.base,
                observation_sha: &self.source_observation_sha256,
                presentation_sha: &self.source_presentation_sha256,
                target_branch: &self.target_branch,
                complete: self.complete,
                labels: self.labels.as_deref(),
                branch_exists: self.branch_exists,
                checkbox: self.rebase_checkbox,
                dashboard_request_absent: self.dashboard_request_absent,
            },
            checked,
            group,
            typed,
        )
    }

    pub(super) fn review(
        &self,
        checked: CheckedPr<'_>,
        group: &Group,
        typed: Option<&Reviewed>,
    ) -> Review {
        // Exact fixed original generated source Group/presentation; the
        // caller cannot supply a different label or invent a source branch.
        let scope = source_closed_history::manual_scope(
            checked.base,
            group,
            &self.source_observation_sha256,
            &self.source_presentation_sha256,
            &self.target_branch,
            typed,
        );
        if self.number != checked.number
            || self.head != checked.head
            || self.base != checked.base
            || !scope
        {
            return Review::new(Status::ScopeUnavailable, None);
        }
        if !self.complete {
            return Review::new(Status::ObservationIncomplete, None);
        }
        let labels = self.labels.as_deref().unwrap_or_default();
        // Defaults come from the two fixed expanded original raw profiles;
        // their actual source comparison verifies these exact labels.
        let signal = if self
            .title
            .as_deref()
            .is_some_and(|title| title.starts_with("rebase!"))
        {
            Signal::Title
        } else if labels.iter().any(|label| label == "rebase") {
            Signal::Label
        } else if self.rebase_checkbox == Some(true) {
            Signal::Checkbox
        } else {
            Signal::None
        };
        let result = |status| Review::new(status, Some(signal));
        if signal == Signal::None {
            return result(Status::NoRequest);
        }
        if checked.pending_or_modified {
            return result(Status::PendingOrModified);
        }
        if checked.needs_approval {
            return result(Status::ApprovalRequired);
        }
        if labels.iter().any(|label| label == "stop-updating") {
            // The full source branch worker has a separate dashboard/checkbox
            // exception. Never infer that exception from this ordinary scope.
            return result(Status::StopUpdating);
        }
        // This bounded normal path deliberately never overrides a missing or
        // held ordinary schedule/internal/commit/branch observation, even where
        // a broader upstream manual branch orchestrator may have exceptions.
        if [
            self.branch_exists,
            self.pr_open,
            self.target_branch_unchanged,
            self.internal_checks_satisfied,
            self.schedule_allows_update,
            self.commit_quota_available,
        ]
        .iter()
        .any(|value| *value != Some(true))
        {
            return result(Status::PreconditionsHeld);
        }
        result(Status::Ready)
    }
}
