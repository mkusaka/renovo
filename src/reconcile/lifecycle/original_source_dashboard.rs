//! Finite ordinary original dashboard body from exact source metadata and a
//! complete separately observed branch-result roster. This is a read-only
//! intent, not a live issue update or provider adapter.
use super::{
    Intent, Item, original_dashboard_refresh, source_branch_capacity, source_internal_checks,
};
use crate::planner::operations::composite::original_internal_checks::Reviewed;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::sync::OnceLock;

const DATA: &str = include_str!("original_dashboard_data.json");
const DATA_SHA: &str = "a55088e462cf9743344ac4406781d2704ba3a826ec8bc67ecb896825cf220847";
const METADATA_SHA: &str = "14749012d409b75ac580a1428b2600a7fdd5a38998bbd7980a1fc583093a35fb";
const ADVANCED_DATA: &str = include_str!("original_dashboard_advanced_data.json");
const ADVANCED_DATA_SHA: &str = "a7018295cf0d2a0f206f559359fe6984969304f2fc03d8de6a059c5d2024a7d7";
const ADVANCED_METADATA_SHA: &str =
    "9ab4f5fe8c21832e6b284e09a7b64bcde5bda40beeb1d1d812882c3c24609957";
const ADVANCED_PREVIOUS_DATA: &str = include_str!("original_dashboard_advanced_previous_data.json");
const ADVANCED_PREVIOUS_SHA: &str =
    "33fc2325c215ff64e3db1f80427969dd4834e243258b1f921fd2420155fb3518";
const COMBINED_PREVIOUS_DATA: &str = include_str!("original_dashboard_combined_previous_data.json");
const COMBINED_PREVIOUS_SHA: &str =
    "eac787e633c857b7189bd21b9080f465260e4b2fc265a38767d0470201cd49b6";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Observation {
    project: String,
    scenario: String,
    base: String,
    source_observation_sha256: String,
    complete: bool,
    ordinary_repo_problems_absent: bool,
    ordinary_config_migration_absent: bool,
    branches: Vec<BranchResult>,
    #[serde(default)]
    include_original_extensions: bool,
    #[serde(default)]
    refresh: Option<RefreshObservation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RefreshObservation {
    previous_branches: Vec<BranchResult>,
    readback: original_dashboard_refresh::Observation,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum ResultKind {
    NeedsApproval,
    MinimumGroupSizeNotMet,
    NotScheduled,
    BranchLimitReached,
    PrLimitReached,
    CommitPerRunLimitReached,
    CommitHourlyLimitReached,
    Error,
    NeedsPrApproval,
    PrEdited,
    Pending,
    AlreadyExisted,
    Automerged,
    Done,
    NoWork,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum BlockedBy {
    BranchAutomerge,
    Other,
}

#[derive(PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct BranchResult {
    source_branch: String,
    result: ResultKind,
    pr_number: Option<u64>,
    blocked_by: Option<BlockedBy>,
}

/// The advanced previous result is an exact measured synthetic ordinary
/// ledger, not a claim that any unknown worker actually ran. Cached/fresh
/// readback is separately compared against its ordinary generated body.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AdvancedPrevious {
    project: String,
    scenario: String,
    source_observation_sha256: String,
    branches: Vec<BranchResult>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CombinedPrevious {
    project: String,
    scenario: String,
    source_observation_sha256: String,
    known: Vec<String>,
    branches: Vec<BranchResult>,
}

fn combined_previous(point: &Point) -> Option<&'static CombinedPrevious> {
    static TABLE: OnceLock<Result<Vec<CombinedPrevious>, &'static str>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        if format!("{:x}", Sha256::digest(COMBINED_PREVIOUS_DATA.as_bytes()))
            != COMBINED_PREVIOUS_SHA
        {
            return Err("invalid fixed combined dashboard roster");
        }
        let entries: Vec<CombinedPrevious> = serde_json::from_str(COMBINED_PREVIOUS_DATA)
            .map_err(|_| "invalid fixed combined dashboard roster")?;
        if entries.len() != 6
            || entries.iter().map(|p| p.branches.len()).sum::<usize>() != 79
            || entries.iter().map(|p| p.known.len()).sum::<usize>() != 69
        {
            return Err("invalid fixed combined dashboard roster");
        }
        Ok(entries)
    });
    let mut matches = table.as_ref().ok()?.iter().filter(|entry| {
        entry.project == point.project
            && entry.scenario == point.scenario
            && entry.source_observation_sha256 == point.source_observation_sha256
    });
    let entry = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    Some(entry)
}

fn advanced_previous_matches(point: &Point, previous: &[BranchResult]) -> bool {
    static TABLE: OnceLock<Result<Vec<AdvancedPrevious>, &'static str>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        if format!("{:x}", Sha256::digest(ADVANCED_PREVIOUS_DATA.as_bytes()))
            != ADVANCED_PREVIOUS_SHA
        {
            return Err("invalid fixed advanced previous dashboard roster");
        }
        let entries: Vec<AdvancedPrevious> = serde_json::from_str(ADVANCED_PREVIOUS_DATA)
            .map_err(|_| "invalid fixed advanced previous dashboard roster")?;
        if entries.len() != 4 || entries.iter().map(|p| p.branches.len()).sum::<usize>() != 72 {
            return Err("invalid fixed advanced previous dashboard roster");
        }
        Ok(entries)
    });
    table.as_ref().is_ok_and(|entries| {
        entries
            .iter()
            .filter(|entry| {
                entry.project == point.project
                    && entry.scenario == point.scenario
                    && entry.source_observation_sha256 == point.source_observation_sha256
                    && entry.branches.as_slice() == previous
            })
            .count()
            == 1
    })
}

#[derive(Deserialize)]
struct Table {
    schema: u8,
    actual_metadata_sha256: String,
    points: Vec<Point>,
}

#[derive(Deserialize)]
struct Point {
    project: String,
    scenario: String,
    local_base: String,
    source_observation_sha256: String,
    config: Config,
    branches: Vec<Branch>,
    package_files: Vec<PackageFile>,
    warning_section_present: bool,
    abandoned_section_present: bool,
}

#[derive(Deserialize)]
struct Config {
    enabled: bool,
    title: String,
    base_branch: String,
    base_branches: Option<Vec<String>>,
    group_by_base: bool,
    autoclose: bool,
    header_raw: Option<String>,
    footer_raw: Option<String>,
    osv_summary: Option<String>,
}

#[derive(Deserialize)]
struct Branch {
    source_branch: String,
    base_branch: String,
    pr_title: String,
    category: Option<String>,
    members: Vec<Member>,
}

#[derive(Deserialize)]
struct Member {
    display_name: String,
}

#[derive(Deserialize)]
struct PackageFile {
    manager: String,
    file: String,
    deps: Vec<Dep>,
}

#[derive(Deserialize)]
struct Dep {
    display_name: String,
    name: Option<String>,
    package_name: Option<String>,
    current_value: Option<String>,
    current_digest: Option<String>,
    locked: Option<String>,
    skip_reason: Option<String>,
    source_url: Option<String>,
    deprecation_message: Option<String>,
    is_abandoned: bool,
    updates: Vec<Update>,
}

#[derive(Deserialize)]
struct Update {
    new_value: Option<String>,
    new_version: Option<String>,
    new_name: Option<String>,
    update_type: Option<String>,
    lockfile_update: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Review {
    status: &'static str,
    source_observation_sha256: Option<String>,
    source_branch_count: usize,
    source_occurrence_count: usize,
    title: Option<String>,
    ordinary_body: Option<String>,
    ordinary_body_complete: bool,
    full_live_dashboard_complete: bool,
    actual_issue_operation: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    refresh: Option<original_dashboard_refresh::Review>,
}

fn point_table() -> Result<&'static [Point], &'static str> {
    static TABLE: OnceLock<Result<Vec<Point>, &'static str>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            if format!("{:x}", Sha256::digest(DATA.as_bytes())) != DATA_SHA {
                return Err("invalid_fixed_dashboard_data");
            }
            let table: Table =
                serde_json::from_str(DATA).map_err(|_| "invalid_fixed_dashboard_data")?;
            if table.schema != 1
                || table.actual_metadata_sha256 != METADATA_SHA
                || table.points.len() != 3
            {
                return Err("invalid_fixed_dashboard_data");
            }
            Ok(table.points)
        })
        .as_ref()
        .map(Vec::as_slice)
        .map_err(|error| *error)
}

fn advanced_point_table() -> Result<&'static [Point], &'static str> {
    static TABLE: OnceLock<Result<Vec<Point>, &'static str>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            if format!("{:x}", Sha256::digest(ADVANCED_DATA.as_bytes())) != ADVANCED_DATA_SHA {
                return Err("invalid fixed advanced dashboard data");
            }
            let table: Table = serde_json::from_str(ADVANCED_DATA)
                .map_err(|_| "invalid fixed advanced dashboard data")?;
            if table.schema != 1
                || table.actual_metadata_sha256 != ADVANCED_METADATA_SHA
                || table.points.len() != 4
                || table.points.iter().map(|p| p.branches.len()).sum::<usize>() != 72
            {
                return Err("invalid fixed advanced dashboard data");
            }
            Ok(table.points)
        })
        .as_deref()
        .map_err(|error| *error)
}

fn result(point: Option<&Point>, status: &'static str, ordinary_body: Option<String>) -> Review {
    Review {
        status,
        source_observation_sha256: point.map(|p| p.source_observation_sha256.clone()),
        source_branch_count: point.map_or(0, |p| p.branches.len()),
        source_occurrence_count: point
            .map_or(0, |p| p.package_files.iter().map(|f| f.deps.len()).sum()),
        title: point.map(|p| p.config.title.clone()),
        ordinary_body_complete: ordinary_body.is_some(),
        ordinary_body,
        full_live_dashboard_complete: false,
        actual_issue_operation: false,
        refresh: None,
    }
}

fn normal_scope(point: &Point) -> bool {
    let c = &point.config;
    c.enabled
        && !c.autoclose
        && !c.group_by_base
        && c.base_branches.is_none()
        && c.osv_summary.as_deref() == Some("none")
        && c.header_raw.as_deref().is_some_and(|v| !v.contains("{{"))
        && c.footer_raw.is_none()
        && point
            .branches
            .iter()
            .all(|b| b.category.is_none() && b.base_branch == c.base_branch)
        && !point.warning_section_present
        && !point.abandoned_section_present
        && !point
            .package_files
            .iter()
            .flat_map(|f| &f.deps)
            .any(|d| d.is_abandoned)
}

type Observed<'a> = (&'a Branch, &'a BranchResult);

fn is_in_progress(result: &BranchResult) -> bool {
    matches!(result.result, ResultKind::Done | ResultKind::NoWork)
        && result.blocked_by != Some(BlockedBy::BranchAutomerge)
}

fn line(body: &mut String, branch: &Branch, result: &BranchResult, action: &str) {
    write!(
        body,
        " - [ ] <!-- {action}-branch={} -->",
        branch.source_branch
    )
    .unwrap();
    if let Some(number) = result.pr_number {
        write!(body, "[{}](../pull/{number})", branch.pr_title).unwrap();
    } else {
        body.push_str(&branch.pr_title);
    }
    let mut seen = BTreeSet::new();
    let members: Vec<_> = branch
        .members
        .iter()
        .filter_map(|m| {
            seen.insert(m.display_name.as_str())
                .then_some(format!("`{}`", m.display_name))
        })
        .collect();
    if members.len() > 1 {
        write!(body, " ({})", members.join(", ")).unwrap();
    }
    body.push('\n');
}

struct Section {
    title: &'static str,
    description: &'static str,
    action: &'static str,
    bulk: Option<(&'static str, &'static str, bool)>,
}

fn section(
    body: &mut String,
    roster: &[Observed<'_>],
    matches: impl Fn(&BranchResult) -> bool,
    specification: Section,
) {
    let rows: Vec<_> = roster.iter().filter(|(_, r)| matches(r)).collect();
    if rows.is_empty() {
        return;
    }
    write!(
        body,
        "## {}\n\n{}\n\n",
        specification.title, specification.description
    )
    .unwrap();
    for (branch, result) in &rows {
        line(body, branch, result, specification.action);
    }
    if let Some((comment, message, lock)) = specification.bulk
        && rows.len() > 1
    {
        write!(
            body,
            " - [ ] <!-- {comment} -->{}**{message}**{}\n\n",
            if lock { "🔐 " } else { "" },
            if lock { " 🔐" } else { "" }
        )
        .unwrap();
    } else {
        body.push('\n');
    }
}

fn branch_sections(body: &mut String, roster: &[Observed<'_>]) {
    use ResultKind::*;
    section(
        body,
        roster,
        |r| r.result == NeedsApproval,
        Section {
            title: "Pending Approval",
            description: "The following branches are pending approval. To create them, click on a checkbox below.",
            action: "approve",
            bulk: Some((
                "approve-all-pending-prs",
                "Create all pending approval PRs at once",
                true,
            )),
        },
    );
    section(
        body,
        roster,
        |r| r.result == MinimumGroupSizeNotMet,
        Section {
            title: "Group Size Not Met",
            description: "The following branches have not met their minimum group size. To create them, click on a checkbox below.",
            action: "approveGroup",
            bulk: None,
        },
    );
    section(
        body,
        roster,
        |r| r.result == NotScheduled,
        Section {
            title: "Awaiting Schedule",
            description: "The following updates are awaiting their schedule. To get an update now, click on a checkbox below.",
            action: "unschedule",
            bulk: Some((
                "create-all-awaiting-schedule-prs",
                "Create all awaiting schedule PRs at once",
                true,
            )),
        },
    );
    section(
        body,
        roster,
        |r| {
            matches!(
                r.result,
                BranchLimitReached
                    | PrLimitReached
                    | CommitPerRunLimitReached
                    | CommitHourlyLimitReached
            )
        },
        Section {
            title: "Rate-Limited",
            description: "The following updates are currently rate-limited. To force their creation now, click on a checkbox below.",
            action: "unlimit",
            bulk: Some((
                "create-all-rate-limited-prs",
                "Create all rate-limited PRs at once",
                true,
            )),
        },
    );
    section(
        body,
        roster,
        |r| r.result == Error,
        Section {
            title: "Errored",
            description: "The following updates encountered an error and will be retried. To force a retry now, click on a checkbox below.",
            action: "retry",
            bulk: None,
        },
    );
    section(
        body,
        roster,
        |r| r.result == NeedsPrApproval,
        Section {
            title: "PR Creation Approval Required",
            description: "The following branches exist but PR creation requires approval. To approve PR creation, click on a checkbox below.",
            action: "approvePr",
            bulk: None,
        },
    );
    section(
        body,
        roster,
        |r| r.result == PrEdited,
        Section {
            title: "PR Edited (Blocked)",
            description: "The following updates have been manually edited so Renovate will no longer make changes. To discard all commits and start over, click on a checkbox below.",
            action: "rebase",
            bulk: None,
        },
    );
    section(
        body,
        roster,
        |r| r.result == Pending,
        Section {
            title: "Pending Status Checks",
            description: "The following updates await pending status checks. To force their creation now, click on a checkbox below.",
            action: "unpend",
            bulk: None,
        },
    );
    section(
        body,
        roster,
        |r| r.result != Automerged && r.blocked_by == Some(BlockedBy::BranchAutomerge),
        Section {
            title: "Pending Branch Automerge",
            description: "The following updates await pending status checks before automerging. To abort the branch automerge and create a PR instead, click on a checkbox below.",
            action: "approvePr",
            bulk: None,
        },
    );
    section(
        body,
        roster,
        |r| is_in_progress(r) && (r.blocked_by.is_some() || r.pr_number.is_none()),
        Section {
            title: "Other Branches",
            description: "The following updates are pending. To force the creation of a PR, click on a checkbox below.",
            action: "other",
            bulk: None,
        },
    );
    section(
        body,
        roster,
        |r| is_in_progress(r) && r.pr_number.is_some() && r.blocked_by.is_none(),
        Section {
            title: "Open",
            description: "The following updates have all been created. To force a retry/rebase of any, click on a checkbox below.",
            action: "rebase",
            bulk: Some((
                "rebase-all-open-prs",
                "Click on this checkbox to rebase all open PRs at once",
                false,
            )),
        },
    );
    section(
        body,
        roster,
        |r| r.result == AlreadyExisted,
        Section {
            title: "PR Closed (Blocked)",
            description: "The following updates are blocked by an existing closed PR. To recreate the PR, click on a checkbox below.",
            action: "recreate",
            bulk: None,
        },
    );
    if roster.iter().all(|(_, r)| r.result == Automerged) {
        body.push_str("This repository currently has no open or pending branches.\n\n");
    }
}

type Deprecation<'a> = (bool, Option<&'a str>);
fn deprecations(body: &mut String, files: &[PackageFile]) {
    let mut rows: BTreeMap<(&str, &str), Deprecation<'_>> = BTreeMap::new();
    for file in files {
        for (index, dep) in file.deps.iter().enumerate() {
            let Some(name) = dep.package_name.as_deref() else {
                continue;
            };
            let replacement = dep
                .updates
                .iter()
                .find(|u| u.update_type.as_deref() == Some("replacement"));
            if dep
                .deprecation_message
                .as_deref()
                .map_or(replacement.is_some(), |s| !s.is_empty())
            {
                let actionable = replacement.is_some_and(|r| {
                    r.new_name.as_deref().is_none_or(|n| {
                        !file.deps.iter().enumerate().any(|(i, d)| {
                            i != index
                                && (d.name.as_deref() == Some(n)
                                    || d.package_name.as_deref() == Some(n))
                        })
                    })
                });
                rows.entry((&file.manager, name))
                    .or_insert((actionable, dep.source_url.as_deref()));
            }
        }
    }
    if rows.is_empty() {
        return;
    }
    body.push_str("## Deprecations / Replacements\n> ⚠️ **Warning**\n> \n> The following dependencies are either deprecated or have replacements available.\n\n| Datasource | Package | Replacement PR? |\n|------------|------|--------------|\n");
    for ((manager, name), (actionable, url)) in rows {
        let display = url
            .filter(|u| !u.is_empty())
            .map_or_else(|| format!("`{name}`"), |u| format!("[{name}]({u})"));
        let badge = if actionable {
            "![Available](https://img.shields.io/badge/available-green?style=flat-square)"
        } else {
            "![Unavailable](https://img.shields.io/badge/unavailable-orange?style=flat-square)"
        };
        writeln!(body, "| {manager} | {display} | {badge} |").unwrap();
    }
    body.push('\n');
}

fn value(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|v| !v.is_empty())
}

type ListedFile<'a> = (&'a PackageFile, Vec<&'a Dep>);
fn detected_dependencies(body: &mut String, files: &[PackageFile]) {
    let mut managers: BTreeMap<&str, Vec<ListedFile<'_>>> = BTreeMap::new();
    for file in files {
        let deps: Vec<_> = file
            .deps
            .iter()
            .filter(|d| value(&d.skip_reason).is_none())
            .collect();
        if !deps.is_empty() {
            managers
                .entry(&file.manager)
                .or_default()
                .push((file, deps));
        }
    }
    body.push_str("## Detected Dependencies\n\n");
    if managers.is_empty() {
        body.push_str("None detected\n\n");
        return;
    }
    for (manager, mut files) in managers {
        files.sort_by(|(a, _), (b, _)| a.file.cmp(&b.file));
        write!(
            body,
            "<details><summary>{manager} ({})</summary>\n<blockquote>\n\n",
            files.len()
        )
        .unwrap();
        for (file, deps) in files {
            write!(
                body,
                "<details><summary>{} ({})</summary>\n\n",
                file.file,
                deps.len()
            )
            .unwrap();
            for dep in deps {
                let version = match (
                    value(&dep.current_value),
                    value(&dep.current_digest),
                    value(&dep.locked),
                ) {
                    (Some(v), Some(d), _) => format!("{v}@{d}"),
                    (Some(v), None, _) | (None, Some(v), _) => v.to_owned(),
                    (None, None, Some(v)) => format!("lock file @ {v}"),
                    _ => "unknown version".to_owned(),
                };
                write!(body, " - `{} {version}`", dep.display_name).unwrap();
                let mut seen = BTreeSet::new();
                let updates: Vec<_> = dep
                    .updates
                    .iter()
                    .map(|u| {
                        if u.lockfile_update && value(&u.new_version).is_some() {
                            format!(
                                "`lock file @ {}`",
                                u.new_version.as_deref().unwrap_or_default()
                            )
                        } else {
                            format!(
                                "`{}`",
                                u.new_value
                                    .as_deref()
                                    .or(u.new_version.as_deref())
                                    .unwrap_or("undefined")
                            )
                        }
                    })
                    .filter(|u| seen.insert(u.clone()))
                    .collect();
                if !updates.is_empty() {
                    write!(body, " → [Updates: {}]", updates.join(", ")).unwrap();
                }
                body.push('\n');
            }
            body.push_str("\n</details>\n\n");
        }
        body.push_str("</blockquote>\n</details>\n\n");
    }
}

fn render_body(point: &Point, roster: &[Observed<'_>]) -> String {
    let mut body = String::new();
    if let Some(header) = value(&point.config.header_raw) {
        write!(body, "{header}\n\n").unwrap();
    }
    deprecations(&mut body, &point.package_files);
    branch_sections(&mut body, roster);
    detected_dependencies(&mut body, &point.package_files);
    body
}

/// Advanced source body is still an ordinary scoped synthetic observation.
/// Do not infer completion of a represented Create/Update/Rebase from an
/// intent. The exact current typed source roster and each represented local
/// lifecycle decision must match its ordinary supplied result and PR identity.
fn advanced_roster_matches(
    point: &Point,
    roster: &[Observed<'_>],
    items: &[Item],
    checked: Option<&Reviewed>,
    combined: Option<&CombinedPrevious>,
) -> bool {
    let Some(checked) = checked else {
        return false;
    };
    let summary = &checked.summary;
    if summary.status != "reviewed_finite_ordinary"
        || summary.source_observation_sha256.as_deref()
            != Some(point.source_observation_sha256.as_str())
        || summary.source_branch_count != roster.len()
        || summary
            .source_roster_order
            .iter()
            .map(String::as_str)
            .ne(roster
                .iter()
                .map(|(branch, _)| branch.source_branch.as_str()))
    {
        return false;
    }
    let mut represented = 0;
    if let Some(scope) = combined {
        if scope.branches.len() != roster.len()
            || scope.known.len() + summary.unrepresented_source_branches.len() != roster.len()
            || scope
                .branches
                .iter()
                .zip(roster)
                .any(|(previous, (branch, row))| {
                    let known = scope.known.contains(&branch.source_branch);
                    previous.source_branch != branch.source_branch
                        || known != checked.represents_source_name(&branch.source_branch)
                        || (!known && previous != *row)
                })
        {
            return false;
        }
    }
    for (branch, row) in roster {
        if !checked.represents_source_name(&branch.source_branch) {
            continue;
        }
        represented += 1;
        let mut matches = items
            .iter()
            .filter(|item| item.group == branch.source_branch);
        let Some(item) = matches.next() else {
            return false;
        };
        if matches.next().is_some() {
            return false;
        }
        let status = item
            .source_internal_checks
            .as_ref()
            .map(source_internal_checks::Review::status);
        let ready = status == Some(source_internal_checks::Status::Ready);
        let pending = status == Some(source_internal_checks::Status::Pending);
        let agrees = match item.action {
            Intent::Unchanged => {
                ready
                    && item.number.is_some()
                    && item.number == row.pr_number
                    && matches!(row.result, ResultKind::Done | ResultKind::NoWork)
            }
            Intent::HoldChecks => {
                pending && item.number == row.pr_number && row.result == ResultKind::Pending
            }
            Intent::HoldQuota => {
                let branch_held = item.source_branch_capacity.as_ref().is_some_and(|review| {
                    review.status() == source_branch_capacity::Status::BranchLimitReached
                });
                ready
                    && item.number.is_none()
                    && row.pr_number.is_none()
                    && row.result
                        == if branch_held {
                            ResultKind::BranchLimitReached
                        } else {
                            ResultKind::PrLimitReached
                        }
            }
            Intent::HoldClosed => {
                (ready || pending)
                    && row.result == ResultKind::AlreadyExisted
                    && row.pr_number.is_some()
            }
            _ => false,
        };
        if !agrees {
            return false;
        }
    }
    represented == combined.map_or(summary.represented_app_groups, |scope| scope.known.len())
}

pub(super) fn review(
    base: &str,
    snapshot_complete: bool,
    dashboard_enabled: bool,
    items: &[Item],
    input: &Observation,
    checked: Option<&Reviewed>,
) -> Review {
    let advanced = matches!(input.scenario.as_str(), "all_ready" | "mixed_age");
    let points = if advanced {
        advanced_point_table()
    } else {
        point_table()
    };
    let Ok(points) = points else {
        return result(None, "fixed_source_unavailable", None);
    };
    let Some(point) = points.iter().find(|p| {
        p.project == input.project
            && p.scenario == input.scenario
            && p.local_base == base
            && p.local_base == input.base
            && p.source_observation_sha256 == input.source_observation_sha256
    }) else {
        return result(None, "source_scope_unavailable", None);
    };
    if !dashboard_enabled {
        return result(Some(point), "ordinary_dashboard_disabled", None);
    }
    if !snapshot_complete
        || !input.complete
        || !input.ordinary_repo_problems_absent
        || !input.ordinary_config_migration_absent
        || input.branches.len() != point.branches.len()
    {
        return result(Some(point), "ordinary_roster_incomplete", None);
    }
    if !normal_scope(point) {
        return result(Some(point), "ordinary_sections_unobserved", None);
    }
    let roster: Vec<_> = point.branches.iter().zip(&input.branches).collect();
    if roster
        .iter()
        .any(|(branch, row)| branch.source_branch != row.source_branch || row.pr_number == Some(0))
    {
        return result(Some(point), "ordinary_roster_incomplete", None);
    }
    let combined = if input.include_original_extensions {
        let Some(scope) = combined_previous(point) else {
            return result(Some(point), "ordinary_source_action_unobserved", None);
        };
        Some(scope)
    } else {
        None
    };
    if (advanced || combined.is_some())
        && !advanced_roster_matches(point, &roster, items, checked, combined)
    {
        return result(Some(point), "ordinary_source_action_unobserved", None);
    }
    // Only the exact prior source-closed review may establish the closed
    // category/number of the historical ordinary roster. Other source
    // branch states are complete scoped synthetic observations, not a live
    // provider status or authorization.
    for (branch, row) in &roster {
        let matched = items.iter().any(|item| {
            item.group == branch.source_branch
                && item.action == Intent::HoldClosed
                && item.source_closed_history.as_ref().is_some_and(|h| {
                    h.has_closed_match(
                        &point.source_observation_sha256,
                        &branch.source_branch,
                        row.pr_number,
                    )
                })
        });
        if (row.result == ResultKind::AlreadyExisted) != matched {
            return result(Some(point), "ordinary_closed_history_unobserved", None);
        }
    }
    let body = render_body(point, &roster);
    let mut review = result(Some(point), "ready_finite_ordinary", Some(body.clone()));
    if let Some(refresh) = &input.refresh {
        let prior: Vec<_> = point
            .branches
            .iter()
            .zip(&refresh.previous_branches)
            .collect();
        let previous_complete = prior.len() == point.branches.len()
            && refresh.previous_branches.len() == point.branches.len()
            && prior.iter().all(|(branch, row)| {
                if branch.source_branch != row.source_branch || row.pr_number == Some(0) {
                    return false;
                }
                row.result != ResultKind::AlreadyExisted
                    || items.iter().any(|item| {
                        item.group == branch.source_branch
                            && item.action == Intent::HoldClosed
                            && item.source_closed_history.as_ref().is_some_and(|history| {
                                history.has_closed_match(
                                    &point.source_observation_sha256,
                                    &branch.source_branch,
                                    row.pr_number,
                                )
                            })
                    })
            });
        let previous_source_verified = if let Some(scope) = combined {
            scope.branches == refresh.previous_branches
        } else {
            !advanced || advanced_previous_matches(point, &refresh.previous_branches)
        };
        review.refresh = Some(if previous_complete && previous_source_verified {
            original_dashboard_refresh::review(
                &body,
                &render_body(point, &prior),
                &refresh.readback,
            )
        } else {
            original_dashboard_refresh::Review::unavailable()
        });
    }
    review
}
