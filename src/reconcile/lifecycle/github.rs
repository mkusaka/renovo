//! Offline inspection of one GitHub PR. The supervisor must authenticate
//! ledger and approval provenance and bind each capture to its API endpoint.
//! No issue changes, network access, merge request or authorization token.
mod live;
use super::{Group, Policy, RequiredCheck, RunList, same_updates};
pub use live::collect;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, io::Read};

const INVALID: &str = "invalid GitHub lifecycle snapshot";
const LIMIT: u64 = 4 * 1024 * 1024;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Scope {
    repository_id: u64,
    number: u64,
    #[serde(default, deserialize_with = "super::presets::present")]
    pull_id: Option<std::num::NonZeroU64>,
    base: String,
    base_sha: String,
    branch: String,
    head: String,
    group: Group,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    scope: Scope,
    actor_id: u64,
}

#[derive(Deserialize, PartialEq, Eq)]
struct Identity {
    id: u64,
}

#[derive(Deserialize, PartialEq, Eq)]
struct Tip {
    #[serde(rename = "ref")]
    branch: String,
    sha: String,
    repo: Identity,
}

// Accept unrelated GitHub fields; never echo the response or use its URLs.
#[derive(Deserialize, PartialEq, Eq)]
struct Pull {
    #[serde(default, deserialize_with = "super::presets::present")]
    id: Option<u64>,
    number: u64,
    state: String,
    user: Identity,
    draft: bool,
    merged: bool,
    closed_at: Option<String>,
    merged_at: Option<String>,
    merged_by: Option<Identity>,
    mergeable: Option<bool>,
    mergeable_state: String,
    auto_merge: serde_json::Value,
    base: Tip,
    head: Tip,
}

#[derive(Deserialize, PartialEq, Eq)]
struct Reviewer {
    id: u64,
    #[serde(default, rename = "type", deserialize_with = "super::presets::present")]
    kind: Option<String>,
}

#[derive(Deserialize, PartialEq, Eq)]
struct Review {
    id: u64,
    user: Reviewer,
    commit_id: String,
    state: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observed {
    scope: Scope,
    before: Pull,
    after: Pull,
    runs: RunList,
    review_pages: Vec<Vec<Review>>,
    complete: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    schema: u8,
    expected: Scope,
    bot_id: u64,
    authorized_approvers: Vec<u64>,
    required_reviewers: Vec<u64>,
    required_checks: Vec<RequiredCheck>,
    approval: Option<Approval>,
    observed: Observed,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    HoldIncomplete,
    HoldChanged,
    HoldApproval,
    HoldPullRequest,
    HoldChecks,
    HoldReviews,
    ChecksPassed,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub repository_id: u64,
    pub number: u64,
    pub expected_base: String,
    pub expected_head: String,
    pub status: Status,
}

fn component(value: &str) -> bool {
    (1..=100).contains(&value.len())
        && !value.starts_with(['.', '-'])
        && !value.ends_with(['.'])
        && !value.contains("..")
        && !value.ends_with(".lock")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

impl Scope {
    fn valid(&self) -> bool {
        let sha = |s: &str| super::revision(s) && !s.bytes().any(|b| b.is_ascii_uppercase());
        let field = |s: &str| {
            !s.is_empty() && s.len() <= 4096 && s.trim() == s && !s.chars().any(char::is_control)
        };
        let mut positions = BTreeSet::new();
        self.repository_id != 0
            && self.number != 0
            && sha(&self.head)
            && sha(&self.base_sha)
            && self.head.len() == self.base_sha.len()
            && self.head != self.base_sha
            && component(&self.base)
            && self.branch.starts_with("renovo/")
            && self.branch.len() <= 256
            && self.branch.split('/').all(component)
            && field(&self.group.name)
            && (1..=1024).contains(&self.group.updates.len())
            && self.group.updates.iter().all(|update| {
                let [file, manager, source, name, current, next] = crate::reconcile::key(update);
                [file, manager, source, name, current, next]
                    .into_iter()
                    .all(field)
                    && current != next
                    && positions.insert((file, manager, source, name, current))
            })
    }

    fn matches(&self, other: &Self) -> bool {
        self.repository_id == other.repository_id
            && self.number == other.number
            && self.pull_id == other.pull_id
            && self.base == other.base
            && self.base_sha == other.base_sha
            && self.branch == other.branch
            && self.head == other.head
            && self.group.name == other.group.name
            && same_updates(&self.group, &other.group)
    }
}

impl Observed {
    fn reviews_pass(&self, required: &[u64], bot: u64) -> bool {
        // The supervisor requests 100 reviews per page through an empty page.
        let Some((last, pages)) = self.review_pages.split_last() else {
            return false;
        };
        if !last.is_empty() || pages.len() > 10 {
            return false;
        }
        let mut ids = BTreeSet::new();
        let mut approvals = BTreeSet::new();
        for (i, page) in pages.iter().enumerate() {
            if !(1..=100).contains(&page.len()) || (i + 1 < pages.len() && page.len() != 100) {
                return false;
            }
            for review in page {
                if review.id == 0
                    || review.user.id == 0
                    || review.commit_id != self.scope.head
                    || !ids.insert(review.id)
                {
                    return false;
                }
                match review.state.as_str() {
                    "COMMENTED" => {}
                    "APPROVED"
                        if review.user.id != bot
                            && review
                                .user
                                .kind
                                .as_deref()
                                .is_none_or(|kind| kind == "User")
                            && approvals.insert(review.user.id) => {}
                    _ => return false,
                }
            }
        }
        required.iter().all(|id| approvals.contains(id))
    }
}

fn validate(
    schema: u8,
    expected: &Scope,
    bot_id: u64,
    authorized_approvers: &[u64],
    required_reviewers: &[u64],
    policy: &Policy,
) -> Result<(), &'static str> {
    let valid = |ids: &[u64]| {
        (1..=100).contains(&ids.len())
            && !ids.contains(&0)
            && !ids.contains(&bot_id)
            && ids.iter().collect::<BTreeSet<_>>().len() == ids.len()
    };
    if schema != 1
        || !expected.valid()
        || bot_id == 0
        || !valid(authorized_approvers)
        || !valid(required_reviewers)
        || policy.required_github_checks.is_empty()
        || !policy.valid_checks()
    {
        return Err(INVALID);
    }
    Ok(())
}

fn check(input: Input) -> Result<Report, &'static str> {
    let Input {
        schema,
        expected,
        bot_id,
        authorized_approvers,
        required_reviewers,
        required_checks,
        approval,
        observed,
    } = input;
    let policy = Policy {
        required_github_checks: required_checks,
        ..Default::default()
    };
    validate(
        schema,
        &expected,
        bot_id,
        &authorized_approvers,
        &required_reviewers,
        &policy,
    )?;
    let pull = &observed.before;
    let status = if !observed.complete {
        Status::HoldIncomplete
    } else if !expected.matches(&observed.scope)
        || observed.before != observed.after
        || pull.id == Some(0)
        || expected.pull_id.is_some_and(|id| pull.id != Some(id.get()))
        || pull.number != expected.number
        || pull.user.id != bot_id
        || pull.head.repo.id != expected.repository_id
        || pull.base.repo.id != expected.repository_id
        || pull.head.branch != expected.branch
        || pull.head.sha != expected.head
        || pull.base.branch != expected.base
        || pull.base.sha != expected.base_sha
    {
        Status::HoldChanged
    } else if approval
        .is_none_or(|a| !authorized_approvers.contains(&a.actor_id) || !expected.matches(&a.scope))
    {
        Status::HoldApproval
    } else if pull.state != "open"
        || pull.draft
        || pull.merged
        || pull.closed_at.is_some()
        || pull.merged_at.is_some()
        || pull.merged_by.is_some()
        || pull.mergeable != Some(true)
        || pull.mergeable_state != "clean"
        || !pull.auto_merge.is_null()
    {
        Status::HoldPullRequest
    } else if !policy.runs_pass(&expected.head, Some(&observed.runs)) {
        Status::HoldChecks
    } else if !observed.reviews_pass(&required_reviewers, bot_id) {
        Status::HoldReviews
    } else {
        Status::ChecksPassed
    };
    Ok(Report {
        repository_id: expected.repository_id,
        number: expected.number,
        expected_base: expected.base_sha,
        expected_head: expected.head,
        status,
    })
}

/// Inspect a trusted offline snapshot. A successful result is descriptive
/// only. Consumers must refresh observations and recheck all write policy.
pub fn inspect(reader: impl Read) -> Result<Report, &'static str> {
    let mut data = zeroize::Zeroizing::new(Vec::new());
    reader
        .take(LIMIT + 1)
        .read_to_end(&mut data)
        .map_err(|_| INVALID)?;
    if data.len() as u64 > LIMIT {
        return Err(INVALID);
    }
    check(serde_json::from_slice(&data).map_err(|_| INVALID)?)
}
