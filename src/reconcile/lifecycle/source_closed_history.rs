//! Ordinary source closed-history matching for independently measured original
//! presentation/recreateClosed witnesses. No closed PR is reopened, created,
//! updated or read from a provider.
use crate::Group;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;

const MAX_HISTORY: usize = 4096;
// Historical source and common-current presentations are separately actually
// observed and joined only by exact source observation and Group identity.
// Keep runtime data in the source package; the ordinary integration test
// independently checks these bytes against the captured source witness.
const PRESENTATION_TABLE: &str = include_str!("source_closed_history_presentations.json");
const PRESENTATION_TABLE_SHA: &str =
    "222080099b5c9f9f68808f6cceefe0eed5507a9ccfe6843c74846a8f2833a4c3";
const ALL_APP_PRESENTATIONS: &str = include_str!("source_closed_history_all_app_data.json");
const ALL_APP_PRESENTATIONS_SHA: &str =
    "465ae1f7df22b0d5bc1097f992f87bcda399cb7bb28ce5b50adfcc964181787b";
const EXTENSION_PRESENTATIONS: &str = include_str!("source_extension_history_data.json");
const EXTENSION_PRESENTATIONS_SHA: &str =
    "78b58946505fe2e8cd7a772226336630a37cce7e078f0a8b8eb325c70ed92e59";
const EXTENSION_MANUAL_LABELS: &str = include_str!("source_extension_manual_stop_data.json");
const EXTENSION_MANUAL_LABELS_SHA: &str =
    "be583fa65b8f1ed1d51ced8664f572305db5dc6333d995a97b8e06121292c35e";
const ALL_APP_MANUAL_LABELS: &str = include_str!("source_manual_stop_all_app_data.json");
const ALL_APP_MANUAL_LABELS_SHA: &str =
    "53b4867e54499e925279d47c6a883ec39e61b2faef6a68c736e675a079463587";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ManualLabels {
    source_observation_sha256: String,
    source_presentation_sha256: String,
    group: String,
    rebase_label: String,
    stop_updating_label: String,
}

fn all_app_manual_labels() -> Result<&'static [ManualLabels], &'static str> {
    static TABLE: OnceLock<Result<Vec<ManualLabels>, &'static str>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            if format!("{:x}", Sha256::digest(ALL_APP_MANUAL_LABELS.as_bytes()))
                != ALL_APP_MANUAL_LABELS_SHA
            {
                return Err("invalid fixed source manual labels witness");
            }
            let labels: Vec<ManualLabels> = serde_json::from_str(ALL_APP_MANUAL_LABELS)
                .map_err(|_| "invalid fixed source manual labels witness")?;
            if labels.len() != 38
                || labels.iter().any(|row| {
                    row.rebase_label != "rebase" || row.stop_updating_label != "stop-updating"
                })
            {
                return Err("invalid fixed source manual labels witness");
            }
            Ok(labels)
        })
        .as_deref()
        .map_err(|error| *error)
}

fn extension_manual_labels() -> Result<&'static [ManualLabels], &'static str> {
    static TABLE: OnceLock<Result<Vec<ManualLabels>, &'static str>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            if format!("{:x}", Sha256::digest(EXTENSION_MANUAL_LABELS.as_bytes()))
                != EXTENSION_MANUAL_LABELS_SHA
            {
                return Err("invalid fixed extension source labels witness");
            }
            let rows: Vec<ManualLabels> = serde_json::from_str(EXTENSION_MANUAL_LABELS)
                .map_err(|_| "invalid fixed extension source labels witness")?;
            if rows.len() != 31
                || rows
                    .iter()
                    .any(|r| r.rebase_label != "rebase" || r.stop_updating_label != "stop-updating")
            {
                return Err("invalid fixed extension source labels witness");
            }
            Ok(rows)
        })
        .as_deref()
        .map_err(|e| *e)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Observation {
    base: String,
    target_branch: String,
    source_observation_sha256: String,
    source_presentation_sha256: String,
    complete: bool,
    closed: Vec<ClosedPr>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum NonOpenState {
    Closed,
    Merged,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Readback {
    Closed,
    Merged,
    Missing,
    Open,
    Unknown,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClosedPr {
    number: u64,
    branch: String,
    pr_title: String,
    target_branch: String,
    // The trusted caller's closed/non-open lookup observation, separate from
    // a later exact PR readback. A missing readback is not guessed to be closed.
    state: NonOpenState,
    readback: Readback,
    readback_number: Option<u64>,
}

/// Parsed only from the fixed actually measured source presentation
/// witness and independently checked exact source group roster. Never
/// construct this from a caller's claimed recreateClosed value or title.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct VerifiedPresentation {
    source_observation_sha256: String,
    source_presentation_sha256: String,
    local_base: String,
    group: Group,
    branch: String,
    target_branch: String,
    pr_title: String,
    old_branch: Option<String>,
    recreate_closed: bool,
}

#[derive(Deserialize)]
struct Table {
    schema: u8,
    entries: Vec<VerifiedPresentation>,
}

/// Only the fixed internally included actual source presentation witness
/// table can supply a verified search identity. Its raw hash and finite
/// count are checked; arbitrary caller title/recreate flags are not accepted.
pub(super) fn fixed_presentations() -> Result<&'static [VerifiedPresentation], String> {
    static TABLE: OnceLock<Result<Vec<VerifiedPresentation>, &'static str>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            if format!("{:x}", Sha256::digest(PRESENTATION_TABLE.as_bytes()))
                != PRESENTATION_TABLE_SHA
            {
                return Err("invalid fixed source presentation witness");
            }
            let table: Table = serde_json::from_str(PRESENTATION_TABLE)
                .map_err(|_| "invalid fixed source presentation witness")?;
            if table.schema != 1 || table.entries.is_empty() || table.entries.len() > 8 {
                return Err("invalid fixed source presentation witness");
            }
            Ok(table.entries)
        })
        .as_ref()
        .map(Vec::as_slice)
        .map_err(|error| (*error).to_owned())
}

/// Exact ordinary all-app source data is separate from the four established
/// legacy entries. It does not change the finite manual-rebase scope.
fn all_app_presentations() -> Result<&'static [VerifiedPresentation], String> {
    static TABLE: OnceLock<Result<Vec<VerifiedPresentation>, &'static str>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            if format!("{:x}", Sha256::digest(ALL_APP_PRESENTATIONS.as_bytes()))
                != ALL_APP_PRESENTATIONS_SHA
            {
                return Err("invalid fixed all-app source presentation witness");
            }
            let table: Table = serde_json::from_str(ALL_APP_PRESENTATIONS)
                .map_err(|_| "invalid fixed all-app source presentation witness")?;
            if table.schema != 1
                || table.entries.len() != 38
                || table.entries.iter().filter(|p| p.recreate_closed).count() != 9
            {
                return Err("invalid fixed all-app source presentation witness");
            }
            Ok(table.entries)
        })
        .as_ref()
        .map(Vec::as_slice)
        .map_err(|error| (*error).to_owned())
}

fn extension_presentations() -> Result<&'static [VerifiedPresentation], &'static str> {
    static TABLE: OnceLock<Result<Vec<VerifiedPresentation>, &'static str>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            if format!("{:x}", Sha256::digest(EXTENSION_PRESENTATIONS.as_bytes()))
                != EXTENSION_PRESENTATIONS_SHA
            {
                return Err("invalid fixed extension source presentation witness");
            }
            let table: Table = serde_json::from_str(EXTENSION_PRESENTATIONS)
                .map_err(|_| "invalid fixed extension source presentation witness")?;
            if table.schema != 1
                || table.entries.len() != 31
                || table.entries.iter().filter(|p| p.recreate_closed).count() != 7
            {
                return Err("invalid fixed extension source presentation witness");
            }
            Ok(table.entries)
        })
        .as_deref()
        .map_err(|e| *e)
}

#[derive(Clone, Copy)]
pub(super) struct Selection {
    entries: &'static [VerifiedPresentation],
    typed: bool,
}

/// Established explicit source observation/presentation IDs always select
/// the original table. The expanded source table is available only for the
/// same complete typed source candidate observation, not caller claims.
pub(super) fn select(
    observed: &Observation,
    checked: Option<&crate::planner::operations::composite::original_internal_checks::Reviewed>,
) -> Result<Selection, String> {
    let legacy = fixed_presentations()?;
    let exact_legacy = legacy.iter().any(|entry| {
        entry.source_observation_sha256 == observed.source_observation_sha256
            && entry.source_presentation_sha256 == observed.source_presentation_sha256
    });
    let typed = !exact_legacy
        && checked.is_some_and(|reviewed| {
            reviewed.summary.status == "reviewed_finite_ordinary"
                && reviewed.summary.source_observation_sha256.as_deref()
                    == Some(observed.source_observation_sha256.as_str())
        });
    Ok(Selection {
        entries: if typed {
            all_app_presentations()?
        } else {
            legacy
        },
        typed,
    })
}

pub(super) fn review_selected(
    base: &str,
    group: &Group,
    observed: &Observation,
    selected: Selection,
    checked: Option<&crate::planner::operations::composite::original_internal_checks::Reviewed>,
) -> (Disposition, Review) {
    if selected.typed && !checked.is_some_and(|reviewed| reviewed.pending_for(group).is_some()) {
        return (
            Disposition::HoldIncomplete,
            Review::new(None, Status::PresentationUnavailable, None),
        );
    }
    // The independently reviewed exact extension group has a separate
    // presentation table. Legacy and app Groups keep their original tables.
    if selected.typed && checked.is_some_and(|r| r.extension_branch_limit(group).is_some()) {
        let Ok(entries) = extension_presentations() else {
            return (
                Disposition::HoldIncomplete,
                Review::new(None, Status::PresentationUnavailable, None),
            );
        };
        return review(base, group, observed, entries);
    }
    review(base, group, observed, selected.entries)
}

/// Reuse the independently measured presentation only for the two actual
/// original current-pin Groups. Other observations are not this bounded
/// ordinary manual-rebase source scope.
pub(super) fn fixed_manual_scope(
    base: &str,
    group: &Group,
    observation: &str,
    presentation: &str,
    target_branch: &str,
) -> bool {
    let original_pin = matches!(
        (base, group.name.as_str()),
        (
            "70283b74d66f9d9255af58ba76c19005acaed634",
            "renovate/definitelytyped"
        ) | (
            "4a91672b3b07f620b6cc79bcb78150617f0560d9386833b7337480192ea0e9ec",
            "renovate/pin-dependencies"
        )
    );
    original_pin
        && fixed_presentations().is_ok_and(|rows| {
            rows.iter()
                .filter(|p| {
                    p.local_base == base
                        && p.source_observation_sha256 == observation
                        && p.source_presentation_sha256 == presentation
                        && p.target_branch == target_branch
                        && p.group.name == group.name
                        && super::super::same_updates(&p.group, group)
                })
                .count()
                == 1
        })
}

/// Legacy two-group observations remain eligible through their exact old
/// presentation. Expanded labels are admitted only for the same independently
/// checked complete candidate observation and exact ordered Group.
pub(super) fn manual_scope(
    base: &str,
    group: &Group,
    observation: &str,
    presentation: &str,
    target_branch: &str,
    typed: Option<&crate::planner::operations::composite::original_internal_checks::Reviewed>,
) -> bool {
    if fixed_manual_scope(base, group, observation, presentation, target_branch) {
        return true;
    }
    let Some(reviewed) = typed.filter(|reviewed| {
        reviewed.summary.status == "reviewed_finite_ordinary"
            && reviewed.summary.source_observation_sha256.as_deref() == Some(observation)
            && reviewed.pending_for(group).is_some()
    }) else {
        return false;
    };
    let presentation_matches = |rows: &[VerifiedPresentation]| {
        rows.iter()
            .filter(|p| {
                p.local_base == base
                    && p.source_observation_sha256 == observation
                    && p.source_presentation_sha256 == presentation
                    && p.target_branch == target_branch
                    && p.group == *group
            })
            .count()
            == 1
    };
    let labels_match = |rows: &[ManualLabels]| {
        rows.iter()
            .filter(|p| {
                p.source_observation_sha256 == observation
                    && p.source_presentation_sha256 == presentation
                    && p.group == group.name
            })
            .count()
            == 1
    };
    if reviewed.extension_branch_limit(group).is_some() {
        extension_presentations().is_ok_and(presentation_matches)
            && extension_manual_labels().is_ok_and(labels_match)
    } else {
        all_app_presentations().is_ok_and(presentation_matches)
            && all_app_manual_labels().is_ok_and(labels_match)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Disposition {
    Continue,
    HoldIncomplete,
    HoldClosed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    PresentationUnavailable,
    HistoryIncomplete,
    ScopeMismatch,
    SourceRecreationAllowed,
    NoMatchingClosedPr,
    MatchingClosedPr,
    MatchingMergedPr,
    MatchingPrMissing,
    MatchingPrReopened,
    AmbiguousHistory,
    ReadbackUnavailable,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Review {
    status: Status,
    source_observation_sha256: Option<String>,
    source_presentation_sha256: Option<String>,
    source_branch: Option<String>,
    target_branch: Option<String>,
    pr_title: Option<String>,
    recreate_closed: Option<bool>,
    matched_closed_number: Option<u64>,
}

impl Review {
    pub(super) fn has_closed_match(
        &self,
        observation: &str,
        branch: &str,
        number: Option<u64>,
    ) -> bool {
        self.status == Status::MatchingClosedPr
            && number.is_some()
            && self.matched_closed_number == number
            && self.source_observation_sha256.as_deref() == Some(observation)
            && self.source_branch.as_deref() == Some(branch)
    }

    fn new(
        presentation: Option<&VerifiedPresentation>,
        status: Status,
        number: Option<u64>,
    ) -> Self {
        Self {
            status,
            source_observation_sha256: presentation.map(|p| p.source_observation_sha256.clone()),
            source_presentation_sha256: presentation.map(|p| p.source_presentation_sha256.clone()),
            source_branch: presentation.map(|p| p.branch.clone()),
            target_branch: presentation.map(|p| p.target_branch.clone()),
            pr_title: presentation.map(|p| p.pr_title.clone()),
            recreate_closed: presentation.map(|p| p.recreate_closed),
            matched_closed_number: number,
        }
    }
}

fn matches(row: &ClosedPr, source: &VerifiedPresentation, branch: &str) -> bool {
    row.branch == branch
        && row.pr_title == source.pr_title
        && row.target_branch == source.target_branch
        && matches!(row.state, NonOpenState::Closed | NonOpenState::Merged)
}

/// The fixed verified presentation table is not supplied by the caller.
/// Source observation identity is separate from the actual local base.
pub(super) fn review(
    base: &str,
    group: &Group,
    observed: &Observation,
    verified_presentations: &[VerifiedPresentation],
) -> (Disposition, Review) {
    let mut match_presentation = verified_presentations.iter().filter(|p| {
        p.source_observation_sha256 == observed.source_observation_sha256
            && p.source_presentation_sha256 == observed.source_presentation_sha256
            && p.group.name == group.name
            && super::super::same_updates(&p.group, group)
    });
    let Some(presentation) = match_presentation.next() else {
        return (
            Disposition::HoldIncomplete,
            Review::new(None, Status::PresentationUnavailable, None),
        );
    };
    if match_presentation.next().is_some() {
        return (
            Disposition::HoldIncomplete,
            Review::new(None, Status::PresentationUnavailable, None),
        );
    }
    let result = |disposition, status, number| {
        (disposition, Review::new(Some(presentation), status, number))
    };
    if observed.base != base
        || presentation.local_base != base
        || observed.target_branch != presentation.target_branch
    {
        return result(Disposition::HoldIncomplete, Status::ScopeMismatch, None);
    }
    if !observed.complete || observed.closed.len() > MAX_HISTORY {
        return result(Disposition::HoldIncomplete, Status::HistoryIncomplete, None);
    }
    if presentation.recreate_closed {
        // Source prAlreadyExisted skips closed history when recreateClosed is
        // true. This does not override existing create quota/approval gates.
        return result(Disposition::Continue, Status::SourceRecreationAllowed, None);
    }
    // Match branch/title/base together, then an independently verified old
    // source prefix if present. Never identify a PR by its title alone.
    let primary = observed
        .closed
        .iter()
        .filter(|row| matches(row, presentation, &presentation.branch));
    let mut primary = primary;
    let first = primary.next();
    if primary.next().is_some() {
        return result(Disposition::HoldIncomplete, Status::AmbiguousHistory, None);
    }
    let found = if first.is_some() {
        first
    } else if let Some(old) = &presentation.old_branch {
        let mut fallback = observed
            .closed
            .iter()
            .filter(|row| matches(row, presentation, old));
        let first = fallback.next();
        if fallback.next().is_some() {
            return result(Disposition::HoldIncomplete, Status::AmbiguousHistory, None);
        }
        first
    } else {
        None
    };
    let Some(row) = found else {
        return result(Disposition::Continue, Status::NoMatchingClosedPr, None);
    };
    if row.number == 0 {
        return result(
            Disposition::HoldIncomplete,
            Status::ReadbackUnavailable,
            None,
        );
    }
    if matches!(
        row.readback,
        Readback::Closed | Readback::Merged | Readback::Open
    ) && row.readback_number != Some(row.number)
    {
        return result(
            Disposition::HoldIncomplete,
            Status::ReadbackUnavailable,
            Some(row.number),
        );
    }
    if matches!(row.readback, Readback::Missing) && row.readback_number.is_some() {
        return result(
            Disposition::HoldIncomplete,
            Status::ReadbackUnavailable,
            Some(row.number),
        );
    }
    match row.readback {
        Readback::Closed if matches!(row.state, NonOpenState::Closed) => result(
            Disposition::HoldClosed,
            Status::MatchingClosedPr,
            Some(row.number),
        ),
        // The full branch worker distinguishes previously merged PRs from
        // closed PRs, including source automerge changes. That orchestration
        // is not this ordinary closed-only create scope.
        Readback::Closed | Readback::Merged => result(
            Disposition::HoldIncomplete,
            Status::MatchingMergedPr,
            Some(row.number),
        ),
        Readback::Missing => result(
            Disposition::Continue,
            Status::MatchingPrMissing,
            Some(row.number),
        ),
        Readback::Open => result(
            Disposition::HoldIncomplete,
            Status::MatchingPrReopened,
            Some(row.number),
        ),
        Readback::Unknown => result(
            Disposition::HoldIncomplete,
            Status::ReadbackUnavailable,
            Some(row.number),
        ),
    }
}
