//! Pure lifecycle intents. Only the trusted SCM adapter may supply status and
//! approvals. Serialized input itself never establishes authorization.
pub mod github;
mod merge_intent;
mod original_dashboard_refresh;
mod original_source_dashboard;
mod presets;
mod repository_policy;
mod source_branch_capacity;
mod source_closed_history;
mod source_internal_checks;
mod source_manual_rebase;
mod source_priority;
mod source_rebase;
mod source_stop_updating;
use super::{Action, PullRequest, reconcile, same_updates};
use crate::Group;
use crate::planner::operations::composite::original_internal_checks::Reviewed as TypedSourceReview;
pub use crate::planner::operations::composite::original_internal_checks::Summary as SourceInternalChecksSummary;
pub(crate) use merge_intent::reviewed_flags;
pub use merge_intent::{MergeIntent, MergeIntentStatus, MergeMode};
pub use original_source_dashboard::Review as SourceDashboardReview;
pub(crate) use repository_policy::remaining;
use serde::{Deserialize, Serialize};
pub use source_branch_capacity::{
    Review as SourceBranchCapacityReview, Summary as SourceBranchCapacitySummary,
};
pub use source_closed_history::Review as SourceClosedHistoryReview;
pub use source_internal_checks::Review as SourceInternalChecksReview;
pub use source_manual_rebase::Review as SourceManualRebaseReview;
pub use source_rebase::Review as SourceAutoRebaseReview;
pub use source_stop_updating::Review as SourceStopUpdatingReview;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
struct Policy {
    extends: Vec<String>,
    #[serde(deserialize_with = "presets::dashboard")]
    dependency_dashboard: Option<bool>,
    #[serde(deserialize_with = "presets::present")]
    dependency_dashboard_approval: Option<bool>,
    rebase_when_behind: bool,
    source_auto_rebase: bool,
    automerge: bool,
    #[serde(deserialize_with = "presets::present")]
    pr_concurrent_limit: Option<usize>,
    #[serde(deserialize_with = "presets::present")]
    pr_hourly_limit: Option<usize>,
    required_github_checks: Vec<RequiredCheck>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    desired: Vec<Group>,
    #[serde(default, deserialize_with = "presets::present")]
    pr_creation_order: Option<Vec<String>>,
    open: Vec<PullRequest>,
    complete: bool,
    base: String,
    #[serde(default)]
    policy: Policy,
    #[serde(default, deserialize_with = "presets::present")]
    group_merge_intents: Option<Vec<merge_intent::Observation>>,
    #[serde(default)]
    source_group_merge_intents: bool,
    #[serde(default, deserialize_with = "presets::present")]
    repository_merge_profile: Option<merge_intent::Profile>,
    #[serde(default, deserialize_with = "presets::present")]
    repository_lifecycle_policy: Option<repository_policy::Profile>,
    created_last_hour: Option<usize>,
    #[serde(default)]
    source_utc_hour_observation: Option<SourceUtcHourObservation>,
    #[serde(default)]
    source_closed_history: Option<source_closed_history::Observation>,
    #[serde(default)]
    source_internal_checks: Option<source_internal_checks::Observation>,
    #[serde(default)]
    source_branch_capacity: Option<source_branch_capacity::Observation>,
    #[serde(default)]
    source_dashboard: Option<original_source_dashboard::Observation>,
    #[serde(default)]
    approvals: Vec<Approval>,
    #[serde(default)]
    checks: Vec<Check>,
    dashboard: Option<Vec<Entry>>,
}

/// The trusted caller has already scoped these ordinary PR creation events to
/// the repository and source branch prefix. Never fetch or infer events from
/// an unrelated provider or local candidate ref.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SourceUtcHourObservation {
    now: u64,
    created_prs: Vec<u64>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct SourceUtcHourUsage {
    now: u64,
    hour_start: u64,
    created_this_hour: usize,
}

/// Scope the exact group and base to one trusted repository in the SCM adapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    pub base: String,
    pub group: Group,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    number: u64,
    head: String,
    base: String,
    behind: bool,
    required_checks_passed: bool,
    github_runs: Option<RunList>,
    mergeable: bool,
    reviews_satisfied: bool,
    draft: bool,
    #[serde(default)]
    auto_merge_pending: bool,
    #[serde(default)]
    rebase_pending: bool,
    #[serde(default)]
    source_auto_rebase: Option<source_rebase::Observation>,
    #[serde(default)]
    source_manual_rebase: Option<source_manual_rebase::Observation>,
    #[serde(default)]
    source_stop_updating: Option<source_stop_updating::Observation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intent {
    HoldIncomplete,
    HoldClosed,
    HoldManual,
    HoldForeign,
    HoldChecks,
    HoldQuota,
    RequestApproval,
    Create,
    Update,
    Close,
    Rebase,
    Automerge,
    Unchanged,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Item {
    pub group: String,
    pub number: Option<u64>,
    pub expected_head: Option<String>,
    pub action: Intent,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge_intent: Option<MergeIntent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_auto_rebase: Option<source_rebase::Review>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_manual_rebase: Option<source_manual_rebase::Review>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_stop_updating: Option<source_stop_updating::Review>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_closed_history: Option<source_closed_history::Review>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_internal_checks: Option<source_internal_checks::Review>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_branch_capacity: Option<SourceBranchCapacityReview>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DashboardHold {
    Manual,
    Foreign,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub name: String,
    pub number: Option<u64>,
    pub approval_required: bool,
    pub waiting_for_quota: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<DashboardHold>,
    pub versions: Vec<[String; 6]>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Report {
    pub expected_base: String,
    pub decisions: Vec<Item>,
    /// None means leave the dashboard untouched. Empty means remove all managed entries.
    pub dashboard_update: Option<Vec<Entry>>,
    /// Present only for the explicitly supplied source UTC-hour observation;
    /// legacy precomputed usage keeps its exact previous response shape.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_utc_hour_usage: Option<SourceUtcHourUsage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_dashboard: Option<original_source_dashboard::Review>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_internal_checks_summary: Option<SourceInternalChecksSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_branch_capacity_summary: Option<SourceBranchCapacitySummary>,
}

pub(super) fn revision(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value.bytes().all(|b| b.is_ascii_hexdigit())
        && value.bytes().any(|b| b != b'0')
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequiredCheck {
    app_id: u64,
    name: String,
}

#[derive(Deserialize)]
struct RunList {
    total_count: usize,
    check_runs: Vec<Run>,
}

#[derive(Deserialize, PartialEq, Eq)]
struct Run {
    id: u64,
    app: CheckApp,
    name: String,
    head_sha: String,
    status: String,
    conclusion: Option<String>,
}
#[derive(Deserialize, PartialEq, Eq)]
struct CheckApp {
    id: u64,
}

impl Policy {
    fn valid_checks(&self) -> bool {
        let mut unique = BTreeSet::new();
        self.required_github_checks.len() <= 100
            && self.required_github_checks.iter().all(|r| {
                r.app_id != 0
                    && !r.name.trim().is_empty()
                    && r.name.len() <= 255
                    && !r.name.chars().any(char::is_control)
                    && unique.insert((r.app_id, &r.name))
            })
    }

    fn runs_pass(&self, head: &str, runs: Option<&RunList>) -> bool {
        if self.required_github_checks.is_empty() {
            return runs.is_none();
        }
        let Some(list) = runs else {
            return false;
        };
        if list.total_count != list.check_runs.len() || list.total_count > 1000 {
            return false;
        }
        let mut by_name = BTreeMap::new();
        let mut ids = BTreeSet::new();
        for row in &list.check_runs {
            if row.head_sha != head
                || row.id == 0
                || row.app.id == 0
                || !ids.insert(row.id)
                || by_name
                    .insert((row.app.id, row.name.as_str()), row)
                    .is_some()
            {
                return false;
            }
        }
        self.required_github_checks.iter().all(|rule| {
            by_name
                .get(&(rule.app_id, rule.name.as_str()))
                .is_some_and(|row| {
                    row.status == "completed" && row.conclusion.as_deref() == Some("success")
                })
        })
    }

    fn existing_source_auto(
        &self,
        check: Option<&Check>,
        head: Option<&str>,
        base: &str,
        merge_intent: Option<MergeIntent>,
        automerge: bool,
        target_and_approval: Option<(&Group, bool, Option<&TypedSourceReview>)>,
    ) -> (
        Intent,
        Option<source_rebase::Review>,
        Option<source_manual_rebase::Review>,
    ) {
        let Some(c) = check else {
            return (Intent::HoldChecks, None, None);
        };
        if c.base != base
            || Some(c.head.as_str()) != head
            || c.head.eq_ignore_ascii_case(base)
            || c.draft
        {
            return (Intent::HoldChecks, None, None);
        }
        let Some(review) = c.source_auto_rebase.as_ref().and_then(|observed| {
            observed.review(
                merge_intent?.status,
                c.behind,
                c.rebase_pending || c.auto_merge_pending,
            )
        }) else {
            return (Intent::HoldChecks, None, None);
        };
        let manual = c
            .source_manual_rebase
            .as_ref()
            .zip(target_and_approval)
            .map(|(observed, (group, needs_approval, typed))| {
                observed.review(
                    source_manual_rebase::CheckedPr {
                        number: c.number,
                        head: &c.head,
                        base,
                        pending_or_modified: review.pending() || review.modified(),
                        needs_approval,
                    },
                    group,
                    typed,
                )
            });
        let action = if let Some(status) = manual.as_ref().map(source_manual_rebase::Review::status)
            && status != source_manual_rebase::Status::NoRequest
        {
            match status {
                source_manual_rebase::Status::Ready => Intent::Rebase,
                source_manual_rebase::Status::PendingOrModified => Intent::Unchanged,
                _ => Intent::HoldChecks,
            }
        } else if review.pending() || review.modified() {
            Intent::Unchanged
        } else if review.needs_rebase() {
            Intent::Rebase
        } else {
            // Source-auto branch reuse must never broaden the old independent
            // merge eligibility: preserve all existing checked merge gates.
            self.existing(Some(c), head, base, automerge)
        };
        (action, Some(review), manual)
    }

    fn existing(
        &self,
        check: Option<&Check>,
        head: Option<&str>,
        base: &str,
        automerge: bool,
    ) -> Intent {
        if !automerge && !self.rebase_when_behind {
            return Intent::Unchanged;
        }
        let Some(c) = check else {
            return Intent::HoldChecks;
        };
        if c.base != base
            || Some(c.head.as_str()) != head
            || c.head.eq_ignore_ascii_case(base)
            || c.draft
        {
            return Intent::HoldChecks;
        }
        if c.rebase_pending || c.auto_merge_pending {
            return Intent::Unchanged;
        }
        if c.behind {
            return if self.rebase_when_behind {
                Intent::Rebase
            } else {
                Intent::HoldChecks
            };
        }
        if !automerge {
            return Intent::Unchanged;
        }
        if c.mergeable
            && c.required_checks_passed
            && c.reviews_satisfied
            && self.runs_pass(&c.head, c.github_runs.as_ref())
        {
            Intent::Automerge
        } else {
            Intent::HoldChecks
        }
    }
}

/// Compute intentions only. Re-read authorization and compare both refs before
/// any future write. Never accept the CLI's JSON as proof of an approval.
pub fn evaluate(data: &[u8]) -> Result<Report, String> {
    if data.len() > 16 * 1024 * 1024 {
        return Err("invalid lifecycle state".into());
    }
    let mut input: Snapshot =
        crate::unique_json::from_object(data).map_err(|_| "invalid lifecycle state")?;
    let policy = &input.policy;
    let mut settings = policy.settings()?;
    if !policy.valid_checks() {
        return Err("invalid required checks".into());
    }
    if !revision(&input.base)
        || input
            .open
            .iter()
            .any(|pr| pr.head.len() != input.base.len() || !revision(&pr.head))
    {
        return Err("invalid revisions or dashboard policy".into());
    }
    if let Some(profile) = &input.repository_lifecycle_policy {
        if input
            .repository_merge_profile
            .as_ref()
            .is_some_and(|merge| !profile.matches_merge_profile(merge))
        {
            return Err("inconsistent repository policy profiles".into());
        }
        profile.restrict(&input.base, &mut settings)?;
    }
    if policy.source_auto_rebase {
        if policy.rebase_when_behind
            || !input
                .repository_lifecycle_policy
                .as_ref()
                .is_some_and(repository_policy::Profile::original_source_auto_rebase)
            || (input.group_merge_intents.is_none() && !input.source_group_merge_intents)
        {
            return Err("invalid ordinary original source-auto rebase scope".into());
        }
    } else if input.checks.iter().any(|check| {
        check.source_auto_rebase.is_some()
            || check.source_manual_rebase.is_some()
            || check.source_stop_updating.is_some()
    }) {
        return Err("source-auto rebase observation without trusted opt-in".into());
    }
    let source_internal_checks = input.source_internal_checks.take().map(|observation| {
        observation.resolve(
            &input.base,
            input
                .repository_lifecycle_policy
                .as_ref()
                .map(repository_policy::Profile::source_config_sha256),
            input.complete,
        )
    });
    let mut branch_capacity = input.source_branch_capacity.take().map(|observation| {
        observation.resolve(&input.base, input.complete, source_internal_checks.as_ref())
    });
    let mut decisions = reconcile(&input.desired, &input.open, input.complete)?;
    let desired: BTreeMap<_, _> = input.desired.iter().map(|g| (g.name.as_str(), g)).collect();
    if input.source_group_merge_intents
        && (input.group_merge_intents.is_some() || input.repository_merge_profile.is_some())
    {
        return Err("ambiguous repository merge scope".into());
    }
    let group_merge_intents = match (&input.group_merge_intents, &input.repository_merge_profile) {
        (Some(observed), None) => Some(merge_intent::validate(
            &input.base,
            &desired,
            observed,
            policy.automerge,
        )?),
        (None, Some(profile)) => Some(merge_intent::derive_profile(
            &input.base,
            &desired,
            profile,
            policy.automerge,
        )?),
        (None, None) if input.source_group_merge_intents => Some(merge_intent::derive_source(
            &desired,
            source_internal_checks
                .as_ref()
                .ok_or("missing typed source merge intent scope")?,
            policy.automerge,
        )?),
        (None, None) => None,
        (Some(_), Some(_)) => return Err("ambiguous repository merge scope".into()),
    };
    let source_priority = if input.pr_creation_order.is_none() {
        source_internal_checks
            .as_ref()
            .map(|checked| source_priority::order(checked, &desired))
            .transpose()?
            .flatten()
    } else {
        None
    };
    let priority_order = input
        .pr_creation_order
        .as_deref()
        .or(source_priority.as_deref());
    if let Some(order) = priority_order {
        let ranks: BTreeMap<_, _> = order
            .iter()
            .enumerate()
            .map(|(rank, name)| (name.as_str(), rank))
            .collect();
        if order.len() != desired.len() || ranks.keys().ne(desired.keys()) {
            return Err("invalid PR creation order".into());
        }
        decisions.sort_by_key(|decision| {
            ranks
                .get(decision.group.as_str())
                .copied()
                .unwrap_or(usize::MAX)
        });
    }
    let mut reports = BTreeMap::new();
    for check in &input.checks {
        if reports.insert(check.number, check).is_some() {
            return Err("ambiguous check status".into());
        }
    }
    let mut approved = BTreeSet::new();
    for a in &input.approvals {
        if a.base == input.base
            && desired
                .get(a.group.name.as_str())
                .is_some_and(|group| same_updates(group, &a.group))
        {
            approved.insert(a.group.name.as_str());
        }
    }
    // An explicit source observation and the legacy precomputed usage are
    // distinct trusted input forms, never two values to combine or override.
    let source_utc_hour_usage = match &input.source_utc_hour_observation {
        Some(observation) => {
            if input.created_last_hour.is_some() {
                return Err("ambiguous lifecycle hourly usage".into());
            }
            let (hour_start, created_this_hour) =
                crate::planner::operations::limits::source_utc_hour_usage(
                    observation.now,
                    &observation.created_prs,
                )
                .map_err(|_| "invalid source UTC-hour observation")?;
            Some(SourceUtcHourUsage {
                now: observation.now,
                hour_start,
                created_this_hour,
            })
        }
        None => None,
    };
    let hourly_usage = source_utc_hour_usage
        .as_ref()
        .map(|usage| usage.created_this_hour)
        .or(input.created_last_hour);
    let open_count = input.open.iter().filter(|pr| pr.bot_owned).count();
    let mut available = remaining(settings.concurrent, open_count).min(remaining(
        settings.hourly,
        hourly_usage.unwrap_or(usize::MAX),
    ));
    // Only the fixed independently measured source presentation table can
    // participate in the optional closed-history review.
    let fixed_presentations = input
        .source_closed_history
        .as_ref()
        .map(|observed| source_closed_history::select(observed, source_internal_checks.as_ref()))
        .transpose()?;
    let mut source_history_dashboard_held = false;
    // This finite source intent admits only seven app Groups, not a
    // complete source dashboard roster, even when all selected rows are ready.
    let source_internal_dashboard_held =
        source_internal_checks.is_some() || branch_capacity.is_some();
    let mut dashboard = Vec::new();
    let mut items = Vec::new();
    for decision in decisions {
        let needs_approval = if let Some(target) = desired.get(decision.group.as_str()) {
            settings.requires_approval(target)? && !approved.contains(decision.group.as_str())
        } else {
            false
        };
        let merge_intent = group_merge_intents
            .as_ref()
            .and_then(|scope| scope.get(decision.group.as_str()))
            .copied();
        let automerge = policy.automerge
            && group_merge_intents
                .as_ref()
                .is_none_or(|_| merge_intent.is_some_and(MergeIntent::permits));
        let source_stop_updating = if policy.source_auto_rebase
            && matches!(&decision.action, Action::Update | Action::Unchanged)
        {
            decision
                .number
                .and_then(|n| reports.get(&n).copied())
                .and_then(|check| {
                    let dedicated = check.source_stop_updating.as_ref();
                    let manual_stop = check
                        .source_manual_rebase
                        .as_ref()
                        .filter(|m| m.has_stop_label());
                    if dedicated.is_none() && manual_stop.is_none() {
                        return None;
                    }
                    if dedicated.is_some() && check.source_manual_rebase.is_some() {
                        return Some(source_stop_updating::Review::conflicting());
                    }
                    let Some(target) = desired.get(decision.group.as_str()) else {
                        return Some(source_stop_updating::Review::scope_unavailable());
                    };
                    if check.base != input.base
                        || Some(check.head.as_str()) != decision.expected_head.as_deref()
                        || check.head.eq_ignore_ascii_case(&input.base)
                        || check.draft
                    {
                        return Some(source_stop_updating::Review::scope_unavailable());
                    }
                    let checked = source_stop_updating::CheckedPr {
                        number: check.number,
                        head: &check.head,
                        base: &input.base,
                    };
                    dedicated
                        .map(|observed| {
                            observed.review(checked, target, source_internal_checks.as_ref())
                        })
                        .or_else(|| {
                            manual_stop.map(|observed| {
                                observed.stop_review(
                                    checked,
                                    target,
                                    source_internal_checks.as_ref(),
                                )
                            })
                        })
                })
        } else {
            None
        };
        let stop_status = source_stop_updating
            .as_ref()
            .map(source_stop_updating::Review::status);
        let internal_checks = if input.complete
            && matches!(
                &decision.action,
                Action::Create | Action::Update | Action::Unchanged
            ) {
            source_internal_checks
                .as_ref()
                .zip(desired.get(decision.group.as_str()))
                .map(|(checked, group)| source_internal_checks::Review::for_group(checked, group))
        } else {
            None
        };
        let internal_status = internal_checks
            .as_ref()
            .map(source_internal_checks::Review::status);

        let mut branch_review = if decision.action == Action::Create {
            branch_capacity
                .as_ref()
                .zip(desired.get(decision.group.as_str()))
                .map(|(scope, target)| scope.review(target, source_internal_checks.as_ref()))
        } else {
            None
        };
        let branch_status = branch_review
            .as_ref()
            .map(source_branch_capacity::Review::status);
        let mut source_auto_rebase = None;
        let mut source_manual_rebase = None;
        let source_history = if input.complete && decision.action == Action::Create {
            input
                .source_closed_history
                .as_ref()
                .zip(fixed_presentations)
                .zip(desired.get(decision.group.as_str()))
                .map(|((observed, presentations), target)| {
                    source_closed_history::review_selected(
                        &input.base,
                        target,
                        observed,
                        presentations,
                        source_internal_checks.as_ref(),
                    )
                })
        } else {
            None
        };
        let history_disposition = source_history.as_ref().map(|(disposition, _)| *disposition);
        let action = match decision.action {
            Action::HoldIncomplete => Intent::HoldIncomplete,
            Action::HoldManual => Intent::HoldManual,
            Action::HoldForeign => Intent::HoldForeign,
            Action::Close => Intent::Close,
            Action::Create
                if history_disposition
                    == Some(source_closed_history::Disposition::HoldIncomplete) =>
            {
                source_history_dashboard_held = true;
                Intent::HoldIncomplete
            }
            Action::Create
                if history_disposition == Some(source_closed_history::Disposition::HoldClosed) =>
            {
                // The ordinary dashboard closed-state rendering is not yet
                // represented here. Leave existing dashboard bytes untouched.
                source_history_dashboard_held = true;
                Intent::HoldClosed
            }
            Action::Update | Action::Unchanged
                if stop_status == Some(source_stop_updating::Status::StopUpdating) =>
            {
                Intent::Unchanged
            }
            Action::Update | Action::Unchanged
                if stop_status
                    .is_some_and(|status| status != source_stop_updating::Status::NotSet) =>
            {
                Intent::HoldChecks
            }
            Action::Create | Action::Update | Action::Unchanged
                if internal_status
                    .is_some_and(|status| status != source_internal_checks::Status::Ready) =>
            {
                // Source internal age checks precede ordinary operation.
                // Full pending dashboard state is not inferred from a
                // partial ordinary Group representation.
                Intent::HoldChecks
            }
            Action::Create | Action::Update if needs_approval => Intent::RequestApproval,
            Action::Create
                if branch_status.is_some_and(|status| {
                    matches!(
                        status,
                        source_branch_capacity::Status::Incomplete
                            | source_branch_capacity::Status::Unrepresented
                    )
                }) =>
            {
                Intent::HoldChecks
            }
            Action::Create
                if branch_status == Some(source_branch_capacity::Status::BranchLimitReached) =>
            {
                Intent::HoldQuota
            }
            Action::Create if available == 0 => Intent::HoldQuota,
            Action::Create => {
                available -= 1;
                Intent::Create
            }
            Action::Update => Intent::Update,
            Action::Unchanged if policy.source_auto_rebase => {
                let (intent, review, manual) = policy.existing_source_auto(
                    decision.number.and_then(|n| reports.get(&n)).copied(),
                    decision.expected_head.as_deref(),
                    &input.base,
                    merge_intent,
                    automerge,
                    desired
                        .get(decision.group.as_str())
                        .map(|group| (*group, needs_approval, source_internal_checks.as_ref())),
                );
                source_auto_rebase = review;
                source_manual_rebase = manual;
                intent
            }
            Action::Unchanged => policy.existing(
                decision.number.and_then(|n| reports.get(&n)).copied(),
                decision.expected_head.as_deref(),
                &input.base,
                automerge,
            ),
        };
        if action == Intent::Create
            && let Some((scope, review)) = branch_capacity.as_mut().zip(branch_review.as_mut())
        {
            scope.reserve(review);
        }
        if input.complete
            && settings.dashboard
            && let Some(target) = desired.get(decision.group.as_str())
        {
            let mut versions = target
                .updates
                .iter()
                .map(|u| super::key(u).map(str::to_owned))
                .collect::<Vec<_>>();
            versions.sort_unstable();
            dashboard.push(Entry {
                name: decision.group.clone(),
                number: decision.number,
                approval_required: action == Intent::RequestApproval,
                waiting_for_quota: action == Intent::HoldQuota,
                hold: match action {
                    Intent::HoldManual => Some(DashboardHold::Manual),
                    Intent::HoldForeign => Some(DashboardHold::Foreign),
                    _ => None,
                },
                versions,
            });
        }
        items.push(Item {
            group: decision.group,
            number: decision.number,
            expected_head: decision.expected_head,
            action,
            merge_intent,
            source_auto_rebase,
            source_manual_rebase,
            source_stop_updating,
            source_closed_history: source_history.map(|(_, review)| review),
            source_internal_checks: internal_checks,
            source_branch_capacity: branch_review,
        });
    }
    if priority_order.is_some() {
        // Quota uses the supplied order. Reports retain their canonical group order.
        items.sort_unstable_by(|a, b| a.group.cmp(&b.group));
        dashboard.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    }
    let dashboard_update = (input.complete
        && !source_history_dashboard_held
        && !source_internal_dashboard_held
        && settings.dashboard
        && input.dashboard.as_deref() != Some(dashboard.as_slice())
        && (input.dashboard.is_some() || !dashboard.is_empty()))
    .then_some(dashboard);
    let source_dashboard = input.source_dashboard.as_ref().map(|observed| {
        original_source_dashboard::review(
            &input.base,
            input.complete,
            settings.dashboard,
            &items,
            observed,
            source_internal_checks.as_ref(),
        )
    });
    Ok(Report {
        expected_base: input.base,
        decisions: items,
        dashboard_update,
        source_utc_hour_usage,
        source_dashboard,
        source_internal_checks_summary: source_internal_checks.map(|checked| checked.summary),
        source_branch_capacity_summary: branch_capacity
            .as_ref()
            .map(source_branch_capacity::Scope::summary),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn quota_snapshot() -> Value {
        fn group(name: &str) -> Value {
            json!({
                "name": name,
                "updates": [{
                    "dep": {
                        "current": "1.0.0", "datasource": "npm", "file": "package.json",
                        "manager": "npm", "name": name,
                    },
                    "next": "1.0.1",
                }],
            })
        }
        json!({
            "base": "a".repeat(40),
            "complete": true,
            "desired": [group("z-patch"), group("a-major")],
            "open": [],
            "policy": {"dependencyDashboard": true, "prHourlyLimit": 1},
            "created_last_hour": 0,
        })
    }

    fn run(input: &Value) -> Result<Report, String> {
        evaluate(&serde_json::to_vec(input).unwrap())
    }

    #[test]
    fn explicit_pr_order_allocates_quota_and_keeps_canonical_report_order() {
        let mut input = quota_snapshot();
        let legacy = run(&input).unwrap();
        assert_eq!(legacy.decisions[0].group, "a-major");
        assert_eq!(legacy.decisions[0].action, Intent::Create);
        assert_eq!(legacy.decisions[1].action, Intent::HoldQuota);

        input["pr_creation_order"] = json!(["z-patch", "a-major"]);
        let report = run(&input).unwrap();
        assert_eq!(report.decisions[0].group, "a-major");
        assert_eq!(report.decisions[0].action, Intent::HoldQuota);
        assert_eq!(report.decisions[1].group, "z-patch");
        assert_eq!(report.decisions[1].action, Intent::Create);
        assert_eq!(report.dashboard_update.as_ref().unwrap()[0].name, "a-major");
        assert!(report.dashboard_update.as_ref().unwrap()[0].waiting_for_quota);
        input["desired"].as_array_mut().unwrap().reverse();
        assert_eq!(run(&input).unwrap(), report);
    }

    #[test]
    fn pr_order_preserves_approval_and_incomplete_holds() {
        let mut input = quota_snapshot();
        input["pr_creation_order"] = json!(["z-patch", "a-major"]);
        input["policy"]["dependencyDashboardApproval"] = json!(true);
        input["approvals"] = json!([{"base": input["base"], "group": input["desired"][1]}]);
        let report = run(&input).unwrap();
        assert_eq!(report.decisions[0].action, Intent::Create);
        assert_eq!(report.decisions[1].action, Intent::RequestApproval);

        input["complete"] = json!(false);
        let report = run(&input).unwrap();
        assert_eq!(report.decisions[0].action, Intent::HoldIncomplete);
        assert_eq!(report.decisions[1].action, Intent::HoldIncomplete);
        assert!(report.dashboard_update.is_none());
    }

    #[test]
    fn pr_order_preserves_manual_and_foreign_holds() {
        for (bot_owned, expected) in [(true, Intent::HoldManual), (false, Intent::HoldForeign)] {
            let mut input = quota_snapshot();
            input["pr_creation_order"] = json!(["z-patch", "a-major"]);
            input["open"] = json!([{
                "number": 1, "group": input["desired"][0], "head": "b".repeat(40),
                "bot_owned": bot_owned, "manually_edited": true,
            }]);
            let report = run(&input).unwrap();
            assert_eq!(report.decisions[0].action, Intent::Create);
            assert_eq!(report.decisions[1].action, expected);
        }
    }

    #[test]
    fn pr_order_rejects_inexact_membership_and_null() {
        let mut input = quota_snapshot();
        for order in [
            json!(["a-major"]),
            json!(["a-major", "unknown"]),
            json!(["a-major", "a-major"]),
            json!(["a-major", "z-patch", "z-patch"]),
        ] {
            input["pr_creation_order"] = order;
            assert_eq!(run(&input).unwrap_err(), "invalid PR creation order");
        }
        input["pr_creation_order"] = Value::Null;
        assert_eq!(run(&input).unwrap_err(), "invalid lifecycle state");
    }
}
