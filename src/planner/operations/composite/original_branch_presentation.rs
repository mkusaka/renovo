//! Source-only branch metadata for the original common-current controller.
//! This is not the body of a posted PR. The table is rendered before
//! platform formatting, with the original finite catalog (including the
//! synthetic Action digest), not the separately observed local receipts.
use super::{complete_tree_candidate::Proposal, complete_tree_source::Entry, coverage, digest};
use crate::planner::operations::commit_table;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;

mod static_body;

const COLUMNS: [&str; 5] = ["Package", "Type", "Update", "Change", "Pending"];
type Cells = [String; COLUMNS.len()];

#[derive(Debug, Serialize)]
pub(super) struct Observation {
    status: &'static str,
    metadata: Option<Metadata>,
    full_pr_body_checked: bool,
    remote_stage: bool,
}

#[derive(Debug, Serialize)]
pub(super) struct StaticBody {
    status: &'static str,
    local_body: Option<String>,
    github_body: Option<String>,
    dynamic_enrichment_checked: bool,
    full_pr_body_checked: bool,
    remote_stage: bool,
    holds: [&'static str; 3],
}

impl Observation {
    pub(super) fn static_body(&self, rows: &[Proposal]) -> StaticBody {
        let (status, local_body, github_body) = match self
            .metadata
            .as_ref()
            .and_then(|view| static_body::render(view, rows))
        {
            Some((local, github)) => ("observed_static_template_only", Some(local), Some(github)),
            None => ("hold_unsupported_static_template", None, None),
        };
        StaticBody {
            status,
            local_body,
            github_body,
            dynamic_enrichment_checked: false,
            full_pr_body_checked: false,
            remote_stage: false,
            holds: [
                "dynamic_pr_enrichment_unobserved",
                "existing_pr_context_unobserved",
                "publication_not_authorized",
            ],
        }
    }
}

#[derive(Debug, Serialize)]
struct Metadata {
    source_branch: String,
    commit_message: String,
    commit_body_table: Option<String>,
    pr_title: String,
    pr_body_columns: [&'static str; 5],
    pr_updates_table: String,
    labels: Vec<String>,
    add_labels: Vec<String>,
    reviewers: Vec<String>,
    additional_reviewers: Vec<String>,
    assignees: Vec<String>,
    members: Vec<Member>,
}

#[derive(Debug, Serialize)]
struct Member {
    package_name: Option<String>,
    commit_body_table: bool,
    display_from: String,
    display_to: String,
    display_pending: &'static str,
    pr_body_columns: [&'static str; 5],
    definitions: [&'static str; 5],
}

pub(super) struct Profile(Option<bool>);

impl Profile {
    pub(super) fn capture(config: &str) -> Self {
        // Only these exact original configs have observed empty assignments,
        // no per-rule table override, and the five default presentation columns
        // for the admitted roster. Do not extrapolate from an arbitrary flag.
        let flag = coverage::original_lock_path(&digest(config))
            .and_then(|_| json5::from_str::<Value>(config).ok())
            .and_then(|root| {
                root.as_object()?
                    .get("commitBodyTable")
                    .map_or(Some(false), Value::as_bool)
            });
        Self(flag)
    }

    pub(super) fn observe(
        &self,
        branch: &str,
        rows: &[Proposal],
        inventory: &[Entry],
    ) -> Observation {
        let metadata = self
            .0
            .and_then(|show| render(branch, rows, inventory, show));
        Observation {
            status: if metadata.is_some() {
                "observed_source_metadata"
            } else {
                "hold_unsupported_source_presentation"
            },
            metadata,
            full_pr_body_checked: false,
            remote_stage: false,
        }
    }
}

fn package_name(row: &Proposal, inventory: &[Entry]) -> Option<String> {
    let ordinal = row.occurrence_ordinal?;
    let item = inventory.iter().find(|item| {
        item.manager == row.manager && item.file == row.file && item.ordinal == ordinal
    })?;
    (row.name.as_deref() == Some(item.name.as_str())
        && row.dep_type.as_deref() == item.dep_type
        && row.current_value == item.current_value
        && row.datasource.as_deref() == Some(item.datasource.as_str()))
    .then(|| item.package_name.clone())
}

fn member(row: &Proposal, inventory: &[Entry], show: bool) -> Option<(Member, Cells)> {
    if row.pending || !row.pending_versions.is_empty() || row.lockfile_update || row.executable {
        return None;
    }
    let mut member = Member {
        package_name: None,
        commit_body_table: show,
        display_from: String::new(),
        display_to: String::new(),
        display_pending: "",
        pr_body_columns: COLUMNS,
        definitions: ["default"; 5],
    };
    let mut cells = [
        String::new(),
        row.dep_type.clone().unwrap_or_default(),
        row.kind.into(),
        String::new(),
        String::new(),
    ];
    if row.kind == "lockFileMaintenance" && row.manager == "npm" && row.name.is_none() {
        member.definitions[3] = "lock_refresh";
        cells[3] = "All locks refreshed".into();
        return Some((member, cells));
    }

    let package = package_name(row, inventory)?;
    let name = row.name.as_deref()?;
    let url = row.source_url.as_deref()?;
    cells[0] = format!("[{name}]({url})");
    let current = row.current_value.as_deref()?;
    let next = row.value.as_deref()?;
    match (row.manager, row.datasource.as_deref()?, row.kind) {
        ("npm", "npm", "pin") => {
            member.display_from = current.to_owned();
            member.display_to = next.to_owned();
            member.definitions[3] = "npm_diff";
            let escaped = package.replace('/', "%2f");
            let from = row.current_version.as_deref()?;
            let to = row.release.as_deref()?;
            cells[3] = format!(
                "[`{current}` → `{next}`](https://renovatebot.com/diffs/npm/{escaped}/{from}/{to})"
            );
        }
        ("github-actions", "docker" | "github-tags", "pinDigest")
            if row.current_digest.is_none() =>
        {
            let digest = row.digest.as_deref()?;
            let short = digest.strip_prefix("sha256:").unwrap_or(digest).get(..7)?;
            member.display_to = short.to_owned();
            // The source drops the empty backtick pair but retains the space.
            cells[3] = format!(" → `{short}`");
        }
        ("regex", "github-releases", "replacement") => {
            member.display_from = current.to_owned();
            member.display_to = next.to_owned();
            let replacement = row.new_name.as_deref()?;
            if replacement != name {
                cells[0].push_str(&format!(" → [{replacement}]({url})"));
            }
            cells[3] = format!("`{current}` → `{next}`");
        }
        _ => return None,
    }
    member.package_name = Some(package);
    Some((member, cells))
}

fn subject(rows: &[Proposal], members: &[Member]) -> Option<String> {
    let first = rows.first()?;
    match first.kind {
        "pin" if rows.len() > 1 && rows.iter().all(|p| matches!(p.kind, "pin" | "pinDigest")) => {
            Some("Pin dependencies".into())
        }
        "lockFileMaintenance" if rows.iter().all(|p| p.kind == first.kind) => {
            Some("Lock file maintenance".into())
        }
        "pinDigest" if rows.len() == 1 && first.datasource.as_deref() == Some("docker") => {
            Some(format!(
                "Pin {} Docker tag to {}",
                first.name.as_deref()?,
                members.first()?.display_to
            ))
        }
        "replacement" if rows.len() == 1 => Some(format!(
            "Replace dependency {} with {} {}",
            first.name.as_deref()?,
            first.new_name.as_deref()?,
            first.value.as_deref()?,
        )),
        _ => None,
    }
}

fn pr_table(rows: &[Cells]) -> String {
    // Empty columns are dropped across the whole branch. On these two exact
    // rosters the only duplicate PR keys are identical maintenance rows; keep
    // both in the source membership but print the row once, in source order.
    let active: Vec<_> = (0..COLUMNS.len())
        .filter(|&i| rows.iter().any(|r| !r[i].is_empty()))
        .collect();
    let labels: Vec<_> = active.iter().map(|&i| COLUMNS[i]).collect();
    let mut text = format!(
        "\n\nThis PR contains the following updates:\n\n| {} |\n|{}\n",
        labels.join(" | "),
        "---|".repeat(active.len())
    );
    let mut seen = BTreeSet::new();
    for row in rows {
        if seen.insert(row) {
            text.push('|');
            for &i in &active {
                text.push(' ');
                text.push_str(&row[i]);
                text.push_str(" |");
            }
            text.push('\n');
        }
    }
    text.push_str("\n\n");
    text
}

fn render(branch: &str, rows: &[Proposal], inventory: &[Entry], show: bool) -> Option<Metadata> {
    let mut members = Vec::with_capacity(rows.len());
    let mut cells = Vec::with_capacity(rows.len());
    for row in rows {
        if row.source_branch_name != branch {
            return None;
        }
        let (metadata, values) = member(row, inventory, show)?;
        members.push(metadata);
        cells.push(values);
    }
    let pr_title = subject(rows, &members)?;
    let mut seen = BTreeSet::new();
    let commit_rows: Vec<_> = rows
        .iter()
        .zip(&members)
        .filter_map(|(row, info)| {
            let fields = [
                row.datasource.as_deref()?,
                info.package_name.as_deref()?,
                row.current_version.as_deref()?,
                row.release.as_deref()?,
            ];
            (info.commit_body_table && fields.iter().all(|s| !s.is_empty()) && seen.insert(fields))
                .then_some(fields)
        })
        .collect();
    let commit_body_table = (!commit_rows.is_empty())
        .then(|| commit_table::print_table(&commit_rows))
        .transpose()
        .ok()?;
    let mut commit_message = pr_title.clone();
    if let Some(table) = &commit_body_table {
        commit_message.push_str("\n\n");
        commit_message.push_str(table);
    }
    Some(Metadata {
        source_branch: branch.into(),
        commit_message,
        commit_body_table,
        pr_title,
        pr_body_columns: COLUMNS,
        pr_updates_table: pr_table(&cells),
        labels: vec![],
        add_labels: vec![],
        reviewers: vec![],
        additional_reviewers: vec![],
        assignees: vec![],
        members,
    })
}
