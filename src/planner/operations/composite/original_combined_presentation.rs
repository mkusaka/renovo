//! Printable metadata for the already reviewed original ordinary Group roster.
//! No PR body enrichment, badge lookups, provider calls, or execution. The
//! fixed source observation is compared independently outside production.
use super::{
    complete_tree_candidate::{Proposal, Report},
    complete_tree_source::Entry,
    coverage,
};
use crate::planner::operations::commit_table;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) mod pure_sections;

const DEFAULT: &[&str] = &["Package", "Type", "Update", "Change", "Pending"];
const CONFIDENCE: &[&str] = &["Package", "Change", "Age", "Confidence"];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Summary {
    status: &'static str,
    source_observation_sha256: String,
    rows: Vec<BranchRow>,
    ordinary_presentations: usize,
    full_pr_body_checked: bool,
    actual_badges_checked: bool,
    remote_stage: bool,
    executable: bool,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct BranchRow {
    source_branch: String,
    status: &'static str,
    member_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    metadata: Option<Metadata>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Metadata {
    source_branch: String,
    commit_message: String,
    pr_title: String,
    pr_body_columns: Vec<&'static str>,
    pr_updates_table: String,
    labels: Vec<String>,
    add_labels: Vec<String>,
    reviewers: Vec<String>,
    additional_reviewers: Vec<String>,
    assignees: Vec<String>,
    members: Vec<Member>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Member {
    identity: Value,
    occurrence_ordinal: usize,
    package_name: String,
    commit_body_table: bool,
    display_from: String,
    display_to: String,
    display_pending: String,
    pr_body_columns: &'static [&'static str],
    definitions: Vec<&'static str>,
}
// Match the exact source identity representation, independently from the
// observed presentation fixture. Preserve separate occurrence ordinal as well.
fn identity(p: &Proposal) -> Value {
    json!({"manager":p.manager,"file":p.file,"dep_type":p.dep_type,"name":p.name,
        "type":p.kind,"bucket":p.bucket,"current_value":p.current_value,
        "current_version":p.current_version,"current_digest":p.current_digest,
        "release":p.release,"value":p.value,"digest":p.digest,"pending":p.pending,
        "pending_versions":p.pending_versions,"lockfile_update":p.lockfile_update,
        "source_is_bump":p.source_is_bump,"replace_position":p.replace_position,
        "replace_string":p.replace_string,"new_name":p.new_name,"new_package_name":p.new_package_name,
        "replacement_name":p.replacement_name,"replacement_version":p.replacement_version,
        "datasource":p.datasource,"source_url":p.source_url})
}
fn digest_short(d: &str) -> Option<&str> {
    d.strip_prefix("sha256:").unwrap_or(d).get(..7)
}
fn columns(p: &Proposal) -> Option<&'static [&'static str]> {
    match (p.manager, p.datasource.as_deref()?, p.kind) {
        ("npm", "npm", "major" | "minor" | "patch") => Some(CONFIDENCE),
        ("npm", "npm", "pin")
        | ("npm" | "nodenv", "node-version", "minor" | "major")
        | ("github-actions", "github-tags" | "docker", "pinDigest" | "minor" | "major" | "patch")
        | ("regex", "github-releases", "minor" | "major") => Some(DEFAULT),
        _ => None,
    }
}
fn member(p: &Proposal, inventory: &[Entry], show_table: bool) -> Option<Member> {
    let ordinal = p.occurrence_ordinal?;
    let source = inventory
        .iter()
        .find(|item| item.manager == p.manager && item.file == p.file && item.ordinal == ordinal)?;
    if p.executable
        || p.lockfile_update
        || p.new_name.is_some()
        || p.name.as_deref() != Some(source.name.as_str())
        || p.dep_type.as_deref() != source.dep_type
        || p.current_value != source.current_value
        || p.datasource.as_deref() != Some(source.datasource.as_str())
    {
        return None;
    }
    let (from, to) = if p.kind == "pinDigest" {
        (
            match p.current_digest.as_deref() {
                Some(d) => digest_short(d)?,
                None => "",
            },
            digest_short(p.digest.as_deref()?)?,
        )
    } else {
        (p.current_value.as_deref()?, p.value.as_deref()?)
    };
    let display_pending = match p.pending_versions.as_slice() {
        [] => String::new(),
        [one] => format!("`{one}`"),
        more => format!("`{}` (+{})", more.last()?, more.len() - 1),
    };
    Some(Member {
        identity: identity(p),
        occurrence_ordinal: ordinal,
        package_name: source.package_name.clone(),
        commit_body_table: show_table,
        display_from: from.to_owned(),
        display_to: to.to_owned(),
        display_pending,
        pr_body_columns: columns(p)?,
        definitions: vec![],
    })
}
fn pretty_version(v: &str) -> String {
    if v.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        format!("v{v}")
    } else {
        v.to_owned()
    }
}
fn version_extra(p: &Proposal) -> Option<String> {
    let release = p.release.as_deref()?;
    if p.kind == "major" {
        let major = release.trim_start_matches('v').split('.').next()?;
        if major.is_empty() || !major.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Some(format!("v{major}"))
    } else {
        Some(pretty_version(release))
    }
}
fn titles(rows: &[&Proposal], group: Option<&str>) -> Option<(String, String)> {
    let first = *rows.first()?;
    let (message, suffix) = if rows.iter().all(|p| matches!(p.kind, "pin" | "pinDigest"))
        && group.is_some()
    {
        ("Pin dependencies".to_owned(), "")
    } else if let Some(group) = group {
        // The original source stops printing a group version when different
        // retained targets have different version extras and values.
        let releases = rows
            .iter()
            .map(|p| p.release.as_deref())
            .collect::<BTreeSet<_>>();
        let values = rows
            .iter()
            .map(|p| p.value.as_deref())
            .collect::<BTreeSet<_>>();
        let extras = rows
            .iter()
            .map(|p| version_extra(p))
            .collect::<Option<BTreeSet<_>>>()?;
        if releases.len() > 1 && values.len() > 1 && extras.len() > 1 {
            (
                format!("Update {group}"),
                if first.kind == "major" {
                    " (major)"
                } else {
                    ""
                },
            )
        } else if first.kind == "major" && extras.len() == 1 {
            (format!("Update {group} to {}", extras.first()?), "")
        } else {
            // Pinned non-major group rules remove commitMessageExtra.
            (format!("Update {group}"), "")
        }
    } else {
        let topic = match (
            first.manager,
            first.datasource.as_deref()?,
            first.dep_type.as_deref(),
        ) {
            ("github-actions", "github-tags", _) => format!("{} action", first.name.as_deref()?),
            ("github-actions", "docker", _) => format!("{} Docker tag", first.name.as_deref()?),
            ("npm" | "nodenv", "node-version", _) => "Node.js".into(),
            ("npm", "npm", Some("packageManager")) => first.name.clone()?,
            ("npm", "npm", _) | ("regex", "github-releases", _) => {
                format!("dependency {}", first.name.as_deref()?)
            }
            _ => return None,
        };
        if !matches!(first.kind, "major" | "minor" | "patch") {
            return None;
        }
        (format!("Update {topic} to {}", version_extra(first)?), "")
    };
    let title = format!("{message}{suffix}");
    Some((message, title))
}
fn definition(p: &Proposal, column: &str) -> &'static str {
    if p.manager == "npm" && column == "Change" {
        "npm_diff"
    } else {
        "default"
    }
}
fn render_cell(p: &Proposal, m: &Member, column: &str) -> Option<String> {
    let escaped = m.package_name.replace('/', "%2f");
    Some(match column {
        "Package" => format!("[{}]({})", p.name.as_deref()?, p.source_url.as_deref()?),
        "Type" => p.dep_type.clone().unwrap_or_default(),
        "Update" => p.kind.to_owned(),
        "Change" => {
            let change = format!("`{}` → `{}`", m.display_from, m.display_to).replace("``", "");
            if p.manager == "npm" {
                format!(
                    "[{change}](https://renovatebot.com/diffs/npm/{escaped}/{}/{})",
                    p.current_version.as_deref()?,
                    p.release.as_deref()?
                )
            } else {
                change
            }
        }
        "Pending" => m.display_pending.clone(),
        "Age" => format!(
            "![age](https://developer.mend.io/api/mc/badges/age/{}/{escaped}/{}?slim=true)",
            p.datasource.as_deref()?,
            p.release.as_deref()?
        ),
        "Confidence" => format!(
            "![confidence](https://developer.mend.io/api/mc/badges/confidence/{}/{escaped}/{}/{}?slim=true)",
            p.datasource.as_deref()?,
            p.current_version.as_deref()?,
            p.release.as_deref()?
        ),
        _ => return None,
    })
}
fn row_key(p: &Proposal) -> String {
    [
        p.name.as_deref(),
        p.dep_type.as_deref(),
        p.value.as_deref(),
        p.release.as_deref(),
        p.current_value.as_deref(),
        p.current_version.as_deref(),
        Some(p.kind),
    ]
    .map(|s| s.unwrap_or_default())
    .join("_")
}
fn prefer_new(a: &[String], b: &[String]) -> bool {
    let mut score = 0;
    for (old, new) in a.iter().zip(b) {
        if old != new {
            if old.encode_utf16().count() < new.encode_utf16().count() {
                score += 1;
            } else {
                score -= 1;
            }
        }
    }
    score > 0
}
fn updates_table(rows: &[&Proposal], members: &[Member], cols: &[&str]) -> Option<String> {
    // Source retains insertion order of the significant update key. Distinct
    // occurrences still appear in members, even if rendered table rows dedup.
    let mut ordered: Vec<(String, Vec<String>)> = vec![];
    for (p, m) in rows.iter().zip(members) {
        let key = row_key(p);
        let cells = cols
            .iter()
            .map(|col| render_cell(p, m, col))
            .collect::<Option<Vec<_>>>()?;
        if let Some((_, previous)) = ordered.iter_mut().find(|(k, _)| *k == key) {
            if prefer_new(previous, &cells) {
                *previous = cells;
            }
        } else {
            ordered.push((key, cells));
        }
    }
    let active: Vec<_> = (0..cols.len())
        .filter(|&i| ordered.iter().any(|(_, r)| !r[i].is_empty()))
        .collect();
    let labels: Vec<_> = active
        .iter()
        .map(|&i| match cols[i] {
            "Age" => "[Age](https://docs.renovatebot.com/merge-confidence/)",
            "Confidence" => "[Confidence](https://docs.renovatebot.com/merge-confidence/)",
            other => other,
        })
        .collect();
    let mut text = format!(
        "\n\nThis PR contains the following updates:\n\n| {} |\n|{}\n",
        labels.join(" | "),
        "---|".repeat(active.len())
    );
    let mut seen = BTreeSet::new();
    for (_, row) in ordered {
        let mut line = String::from("|");
        for &i in &active {
            let cell = row[i].replace('|', "\\|");
            let cell = match cell.strip_prefix('@') {
                Some(rest) => format!("@&#8203;{rest}"),
                None => cell,
            };
            line.push(' ');
            line.push_str(&cell);
            line.push_str(" |");
        }
        line.push('\n');
        if seen.insert(line.clone()) {
            text.push_str(&line);
        }
    }
    text.push_str("\n\n");
    Some(text)
}
fn render(
    branch: &str,
    group: Option<&str>,
    rows: &[&Proposal],
    inventory: &[Entry],
    show_table: bool,
) -> Option<Metadata> {
    let (mut commit_message, pr_title) = titles(rows, group)?;
    let mut members = rows
        .iter()
        .map(|p| member(p, inventory, show_table))
        .collect::<Option<Vec<_>>>()?;
    let mut pr_body_columns = vec![];
    for m in &members {
        for &col in m.pr_body_columns {
            if !pr_body_columns.contains(&col) {
                pr_body_columns.push(col);
            }
        }
    }
    for (p, m) in rows.iter().zip(&mut members) {
        m.definitions = pr_body_columns
            .iter()
            .map(|col| definition(p, col))
            .collect();
    }
    if show_table {
        let mut seen = BTreeSet::new();
        let table_rows: Vec<_> = rows
            .iter()
            .zip(&members)
            .filter_map(|(p, m)| {
                let row = [
                    p.datasource.as_deref()?,
                    m.package_name.as_str(),
                    p.current_version.as_deref()?,
                    p.release.as_deref()?,
                ];
                (row.iter().all(|s| !s.is_empty()) && seen.insert(row)).then_some(row)
            })
            .collect();
        if !table_rows.is_empty() {
            commit_message.push_str("\n\n");
            commit_message.push_str(&commit_table::print_table(&table_rows).ok()?);
        }
    }
    let pr_updates_table = updates_table(rows, &members, &pr_body_columns)?;
    Some(Metadata {
        source_branch: branch.to_owned(),
        commit_message,
        pr_title,
        pr_body_columns,
        pr_updates_table,
        labels: vec![],
        add_labels: vec![],
        reviewers: vec![],
        additional_reviewers: vec![],
        assignees: vec![],
        members,
    })
}
pub(super) fn summarize(report: &Report, represented: impl Fn(&str) -> bool) -> Summary {
    let show = coverage::original_lock_path(&report.basis.config_sha256).map(|p| p == "yarn.lock");
    let mut ordinary_presentations = 0;
    let rows: Vec<_> = report
        .branches
        .iter()
        .map(|branch| {
            let known = represented(&branch.name);
            let metadata = if known && branch.finite_membership_complete {
                show.and_then(|show| {
                    let rows = branch
                        .member_indices
                        .iter()
                        .map(|&i| report.flattened.get(i))
                        .collect::<Option<Vec<_>>>()?;
                    if rows.iter().any(|p| p.source_branch_name != branch.name) {
                        return None;
                    }
                    render(
                        &branch.name,
                        branch.display_group_name(),
                        &rows,
                        &report.extraction.inventory,
                        show,
                    )
                })
            } else {
                None
            };
            ordinary_presentations += usize::from(metadata.is_some());
            BranchRow {
                source_branch: branch.name.clone(),
                status: if metadata.is_some() {
                    "observed_source_metadata"
                } else if known {
                    "held_unsupported_source_presentation"
                } else {
                    "held_unrepresented_source_presentation"
                },
                member_count: branch.member_indices.len(),
                metadata,
            }
        })
        .collect();
    let expected = rows
        .iter()
        .filter(|r| represented(&r.source_branch))
        .count();
    Summary {
        status: if ordinary_presentations == expected {
            "reviewed_ordinary_source_presentation"
        } else {
            "held_incomplete_ordinary_source_presentation"
        },
        source_observation_sha256: report.observation_sha256.clone(),
        rows,
        ordinary_presentations,
        full_pr_body_checked: false,
        actual_badges_checked: false,
        remote_stage: false,
        executable: false,
    }
}
