//! Ordinary stop-updating review before existing source auto/manual/update
//! intentions. An observed source label can only hold an existing intent;
//! no check, label, or source exception is permission to modify a branch.
use super::source_closed_history;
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
    labels: Option<Vec<String>>,
    branch_exists: Option<bool>,
    rebase_checkbox: Option<bool>,
    dashboard_request_absent: Option<bool>,
}

#[derive(Clone, Copy)]
pub(super) struct CheckedPr<'a> {
    pub(super) number: u64,
    pub(super) head: &'a str,
    pub(super) base: &'a str,
}

pub(super) struct Facts<'a> {
    pub(super) number: u64,
    pub(super) head: &'a str,
    pub(super) base: &'a str,
    pub(super) observation_sha: &'a str,
    pub(super) presentation_sha: &'a str,
    pub(super) target_branch: &'a str,
    pub(super) complete: bool,
    pub(super) labels: Option<&'a [String]>,
    pub(super) branch_exists: Option<bool>,
    pub(super) checkbox: Option<bool>,
    pub(super) dashboard_request_absent: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Status {
    NotSet,
    StopUpdating,
    SourceExceptionUnobserved,
    ObservationIncomplete,
    ScopeUnavailable,
    ConflictingObservation,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Review {
    status: Status,
    source_stop_requested: Option<bool>,
    label_operation: bool,
    executable: bool,
}

impl Review {
    fn new(status: Status, source_stop_requested: Option<bool>) -> Self {
        Self {
            status,
            source_stop_requested,
            label_operation: false,
            executable: false,
        }
    }

    pub(super) fn scope_unavailable() -> Self {
        Self::new(Status::ScopeUnavailable, None)
    }

    pub(super) fn conflicting() -> Self {
        Self::new(Status::ConflictingObservation, None)
    }

    pub(super) fn status(&self) -> Status {
        self.status
    }
}

pub(super) fn review(
    facts: Facts<'_>,
    checked: CheckedPr<'_>,
    group: &Group,
    typed: Option<&Reviewed>,
) -> Review {
    if facts.number != checked.number
        || facts.head != checked.head
        || facts.base != checked.base
        || !source_closed_history::manual_scope(
            checked.base,
            group,
            facts.observation_sha,
            facts.presentation_sha,
            facts.target_branch,
            typed,
        )
    {
        return Review::scope_unavailable();
    }
    if !facts.complete {
        return Review::new(Status::ObservationIncomplete, None);
    }
    let stop = facts
        .labels
        .unwrap_or_default()
        .iter()
        .any(|label| label == "stop-updating");
    if !stop {
        return Review::new(Status::NotSet, Some(false));
    }
    // The actual ordinary source gate runs only for an existing branch and
    // has separate checked-dashboard/checkbox exceptions. This narrow
    // source scope does not turn any exception into an executable intent.
    if facts.branch_exists != Some(true)
        || facts.checkbox != Some(false)
        || facts.dashboard_request_absent != Some(true)
    {
        return Review::new(Status::SourceExceptionUnobserved, Some(true));
    }
    Review::new(Status::StopUpdating, Some(true))
}

impl Observation {
    pub(super) fn review(
        &self,
        checked: CheckedPr<'_>,
        group: &Group,
        typed: Option<&Reviewed>,
    ) -> Review {
        review(
            Facts {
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
}
