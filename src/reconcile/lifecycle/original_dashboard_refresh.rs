//! Ordinary read-only fixed dashboard refresh: preserve current checked
//! markers already in the exact previous ordinary body. The marker is only
//! display state; neither an operation nor authorization is inferred.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const MAX_BODY: usize = 64 * 1024;
const CHECKED: &str = " - [x] <!-- ";
const UNCHECKED: &str = " - [ ] <!-- ";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Observation {
    complete: bool,
    cached: Readback,
    fresh: Option<Readback>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Readback {
    issue_number: u64,
    body: String,
    body_sha256: String,
}

impl Readback {
    fn valid(&self) -> bool {
        self.issue_number > 0
            && self.body.len() <= MAX_BODY
            && format!("{:x}", Sha256::digest(self.body.as_bytes())) == self.body_sha256
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct CheckedBranch {
    source_branch: String,
    action: String,
    carried: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Review {
    status: &'static str,
    issue_number: Option<u64>,
    would_update: bool,
    proposed_ordinary_body: Option<String>,
    checked_branches: Vec<CheckedBranch>,
    actual_issue_operation: bool,
    operation_authorized: bool,
}

impl Review {
    pub(super) fn unavailable() -> Self {
        Self {
            status: "previous_ordinary_roster_unobserved",
            issue_number: None,
            would_update: false,
            proposed_ordinary_body: None,
            checked_branches: Vec::new(),
            actual_issue_operation: false,
            operation_authorized: false,
        }
    }

    fn for_issue(status: &'static str, issue_number: u64) -> Self {
        Self {
            status,
            issue_number: Some(issue_number),
            ..Self::unavailable()
        }
    }
}

fn normalize(body: &str) -> String {
    body.split_inclusive('\n')
        .map(|line| {
            line.strip_prefix(CHECKED)
                .map_or_else(|| line.to_owned(), |rest| format!("{UNCHECKED}{rest}"))
        })
        .collect()
}

fn marker(line: &str) -> Option<(bool, &str)> {
    let (checked, rest) = if let Some(rest) = line.strip_prefix(CHECKED) {
        (true, rest)
    } else {
        (false, line.strip_prefix(UNCHECKED)?)
    };
    let (comment, _) = rest.split_once(" -->")?;
    Some((checked, comment))
}

fn branch(comment: &str) -> Option<(&str, &str)> {
    let (action, name) = comment.split_once("-branch=")?;
    if matches!(
        action,
        "approve"
            | "approveGroup"
            | "unschedule"
            | "unlimit"
            | "retry"
            | "approvePr"
            | "rebase"
            | "unpend"
            | "other"
            | "recreate"
    ) && !name.is_empty()
    {
        Some((action, name))
    } else {
        None
    }
}

fn selected(body: &str) -> BTreeMap<&str, &str> {
    // The previously checked body must already be exact normalized ordinary
    // source rendering before this finite marker parser can be reached.
    let markers: Vec<_> = body.lines().filter_map(marker).collect();
    let mut rows = BTreeMap::new();
    for &(checked, comment) in &markers {
        if checked && let Some((action, name)) = branch(comment) {
            rows.insert(name, action);
        }
    }
    // The original refresh parser expands these three bulk checkboxes in
    // this order. The rebase-all-open flag is not a per-branch carry.
    for (bulk, selected_action) in [
        ("create-all-rate-limited-prs", "unlimit"),
        ("create-all-awaiting-schedule-prs", "unschedule"),
        ("approve-all-pending-prs", "approve"),
    ] {
        if markers
            .iter()
            .any(|&(checked, comment)| checked && comment == bulk)
        {
            for &(checked, comment) in &markers {
                if !checked
                    && let Some((action, name)) = branch(comment)
                    && action == selected_action
                {
                    rows.insert(name, action);
                }
            }
        }
    }
    rows
}

pub(super) fn review(current: &str, previous: &str, observed: &Observation) -> Review {
    let cached = &observed.cached;
    if !observed.complete || !cached.valid() || normalize(&cached.body) != previous {
        return Review::unavailable();
    }
    // As in the fixed upstream ordinary dashboard refresh, equal cached
    // body is a no-op before a fresh readback is required.
    if cached.body == current {
        return Review::for_issue("unchanged", cached.issue_number);
    }
    let Some(fresh) = observed.fresh.as_ref().filter(|fresh| {
        fresh.valid()
            && fresh.issue_number == cached.issue_number
            && normalize(&fresh.body) == previous
    }) else {
        return Review::for_issue("fresh_ordinary_body_unobserved", cached.issue_number);
    };
    let mut proposed = current.to_owned();
    let mut checked_branches = Vec::new();
    // The source refresh removes branches already selected in the cached
    // ordinary body; only newly selected fresh branches are preserved.
    let already_selected = selected(&cached.body);
    for (name, action) in selected(&fresh.body) {
        if already_selected.contains_key(name) {
            continue;
        }
        let unchecked = format!("{UNCHECKED}{action}-branch={name} -->");
        let checked = format!("{CHECKED}{action}-branch={name} -->");
        let carried = proposed.contains(&unchecked);
        if carried {
            proposed = proposed.replacen(&unchecked, &checked, 1);
        }
        checked_branches.push(CheckedBranch {
            source_branch: name.to_owned(),
            action: action.to_owned(),
            carried,
        });
    }
    Review {
        status: "would_update",
        issue_number: Some(cached.issue_number),
        would_update: true,
        proposed_ordinary_body: Some(proposed),
        checked_branches,
        actual_issue_operation: false,
        operation_authorized: false,
    }
}
