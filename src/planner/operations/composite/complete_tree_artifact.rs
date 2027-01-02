//! Recompute the original candidate request, then replay exact typed literal
//! edits against independently checked in-memory original files. This is not
//! a lock worker, runtime grant, verified artifact receipt or provider write.
use super::{
    INVALID, MAX_TEXT,
    complete_tree_action_artifact::edit_action,
    complete_tree_candidate::{self, Proposal, membership::Branch},
    complete_tree_source::Entry,
    digest, release_metadata,
};
use crate::{lockfile::Strict, providers::npm_literal_preview};
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, ops::Range};

pub(super) enum LiteralOutcome {
    Changed {
        contents: String,
        old_span: Range<usize>,
        new_len: usize,
    },
    HeldSourceLiteralEditFailed,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct Step {
    manager: &'static str,
    file: String,
    dep_index: Option<usize>,
    name: Option<String>,
    #[serde(rename = "type")]
    kind: &'static str,
    new_name: Option<String>,
    new_value: Option<String>,
    new_digest: Option<String>,
    status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    before_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    after_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_kind: Option<&'static str>,
}
impl Step {
    fn new(p: &Proposal) -> Self {
        Self {
            manager: p.manager,
            file: p.file.clone(),
            dep_index: p.occurrence_ordinal,
            name: p.name.clone(),
            kind: p.kind,
            new_name: p.new_name.clone(),
            new_value: p.value.clone(),
            new_digest: p.digest.clone(),
            status: "held_lock_worker_not_invoked",
            before_sha256: None,
            after_sha256: None,
            error_kind: None,
        }
    }
}
#[derive(Debug, Serialize)]
pub(super) struct ChangedFile {
    pub(super) path: String,
    pub(super) before_sha256: String,
    pub(super) after_sha256: String,
    pub(super) contents: String,
}
#[derive(Debug, Serialize)]
pub(super) struct LiteralBranch {
    pub(super) branch: String,
    pub(super) source_literal_sequence_complete: bool,
    steps: Vec<Step>,
    pub(super) changed_files: Vec<ChangedFile>,
    lock_worker_executed: bool,
    actual_registry_verified: bool,
    artifact_complete: bool,
    executable: bool,
    pub(super) operational_holds: Vec<&'static str>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    scope: &'static str,
    pub(super) candidates: complete_tree_candidate::Report,
    // Keep the internally generated typed artifact rows for later checked
    // receipt handoff; serialized snapshots never substitute for them.
    pub(super) source_literal_artifact_witness: Vec<LiteralBranch>,
    finite_complete_tree_literal_review_complete: bool,
    all_source_literal_sequences_complete: bool,
    artifact_complete: bool,
    executable: bool,
}

fn only_occurrence(text: &str, pattern: &str) -> Result<usize, String> {
    let mut found = text.match_indices(pattern);
    let start = found.next().ok_or(INVALID)?.0;
    if found.next().is_some() {
        return Err(INVALID.into());
    }
    Ok(start)
}
fn splice(text: &str, span: Range<usize>, next: &str) -> Result<LiteralOutcome, String> {
    let previous = text.get(span.clone()).ok_or(INVALID)?;
    if next == previous || next.is_empty() {
        return Err(INVALID.into());
    }
    let mut contents = String::with_capacity(
        text.len()
            .checked_sub(previous.len())
            .and_then(|n| n.checked_add(next.len()))
            .filter(|&n| n <= MAX_TEXT)
            .ok_or(INVALID)?,
    );
    contents.push_str(text.get(..span.start).ok_or(INVALID)?);
    contents.push_str(next);
    contents.push_str(text.get(span.end..).ok_or(INVALID)?);
    Ok(LiteralOutcome::Changed {
        contents,
        old_span: span,
        new_len: next.len(),
    })
}

/// Each edit returned by a source manager is checked again for exactly one
/// contiguous changed span, at its occurrence-bound original anchor. This
/// avoids silently splicing repeated rows at a stale offset after an earlier
/// same-file edit changes lengths. No signed arithmetic or unchecked wrap.
#[derive(Default)]
struct Offsets(Vec<(Range<usize>, usize)>);
impl Offsets {
    fn translate(&self, anchor: usize) -> Option<usize> {
        let mut translated = anchor;
        for (span, new_len) in &self.0 {
            if span.contains(&anchor) {
                return None;
            }
            if span.end <= anchor {
                translated = translated.checked_sub(span.len())?.checked_add(*new_len)?;
            }
        }
        Some(translated)
    }
    fn accept(
        &mut self,
        original: &str,
        current: &str,
        anchors: (usize, usize),
        old_span: Range<usize>,
        new_len: usize,
        next: &str,
    ) -> Result<(), String> {
        let (anchor, translated) = anchors;
        if !old_span.contains(&translated)
            || self.translate(anchor) != Some(translated)
            || next.len() > MAX_TEXT
        {
            return Err(INVALID.into());
        }
        let start = anchor
            .checked_sub(translated.checked_sub(old_span.start).ok_or(INVALID)?)
            .ok_or(INVALID)?;
        let end = anchor
            .checked_add(old_span.end.checked_sub(translated).ok_or(INVALID)?)
            .ok_or(INVALID)?;
        let original_span = start..end;
        let old = current.get(old_span.clone()).ok_or(INVALID)?;
        let replacement_end = old_span.start.checked_add(new_len).ok_or(INVALID)?;
        if old.is_empty()
            || original.get(original_span.clone()) != Some(old)
            || self.0.iter().any(|(r, _)| r.start < end && start < r.end)
            || current.get(..old_span.start) != next.get(..old_span.start)
            || current.get(old_span.end..) != next.get(replacement_end..)
            || next
                .get(old_span.start..replacement_end)
                .is_none_or(|v| v == old || v.is_empty())
        {
            return Err(INVALID.into());
        }
        self.0.push((original_span, new_len));
        self.0.sort_by_key(|(r, _)| r.start);
        Ok(())
    }
}

fn same_occurrence(p: &Proposal, row: &Entry) -> bool {
    p.manager == row.manager
        && p.file == row.file
        && p.occurrence_ordinal == Some(row.ordinal)
        && p.name.as_deref() == Some(row.name.as_str())
        && p.dep_type.as_deref() == row.dep_type
        && p.datasource.as_deref() == Some(row.datasource.as_str())
        && p.current_value == row.current_value
        && p.current_digest == row.current_digest
        && p.native_literal_offset == row.native_literal_offset
        && p.replace_string == row.replace_string
        && row.lookup_eligible
        && row.extraction_skip.is_none()
        && !p.executable
        && (!p.source_is_bump
            || (row.manager == "npm"
                && row.dep_type == Some("dependencies")
                && matches!(p.kind, "patch" | "minor")))
}
fn npm_edit(p: &Proposal, row: &Entry, text: &str) -> Result<String, String> {
    if row.file != "package.json"
        || p.new_name.is_some()
        || p.digest.is_some()
        || row.native_literal_offset.is_some()
    {
        return Err(INVALID.into());
    }
    let (old, new) = (
        row.current_value.as_deref().ok_or(INVALID)?,
        p.value.as_deref().ok_or(INVALID)?,
    );
    let section = row.dep_type.ok_or(INVALID)?;
    if matches!(section, "dependencies" | "devDependencies") {
        return Ok(npm_literal_preview::preview(
            text,
            &[npm_literal_preview::Edit {
                section,
                name: &row.name,
                old,
                new,
                pin: p.kind == "pin",
            }],
        )?
        .contents);
    }
    // The original finite tool and engine use separate root JSON fields; do
    // not permit them to enter ordinary package edits or authorize a runtime.
    let Strict(mut expected) = serde_json::from_str::<Strict>(text).map_err(|_| INVALID)?;
    let (old_token, next_token, field) = match (section, row.name.as_str(), p.kind) {
        ("packageManager", "pnpm", "minor" | "major")
            if row.datasource == "npm"
                && semver::Version::parse(old)
                    .is_ok_and(|v| v.pre.is_empty() && v.to_string() == old)
                && semver::Version::parse(new)
                    .is_ok_and(|v| v.pre.is_empty() && v.to_string() == new) =>
        {
            let old_value = format!("pnpm@{old}");
            let next_value = format!("pnpm@{new}");
            if expected["packageManager"].as_str() != Some(&old_value) {
                return Err(INVALID.into());
            }
            (
                format!("\"{old_value}\""),
                format!("\"{next_value}\""),
                ("packageManager", None, next_value),
            )
        }
        ("engines", "node", "minor" | "major" | "patch")
            if row.datasource == "node-version"
                && old == ">=22.18.0"
                && semver::Version::parse(new).is_ok_and(|v| v.to_string() == new) =>
        {
            if expected["engines"]["node"].as_str() != Some(old) {
                return Err(INVALID.into());
            }
            (
                format!("\"{old}\""),
                format!("\"{new}\""),
                ("engines", Some("node"), new.to_owned()),
            )
        }
        _ => return Err(INVALID.into()),
    };
    let at = only_occurrence(text, &old_token)?;
    let LiteralOutcome::Changed { contents, .. } = splice(
        text,
        at..at.checked_add(old_token.len()).ok_or(INVALID)?,
        &next_token,
    )?
    else {
        return Err(INVALID.into());
    };
    match field {
        (section, Some(name), v) => expected[section][name] = Value::String(v),
        (section, None, v) => expected[section] = Value::String(v),
    }
    let Strict(actual) = serde_json::from_str::<Strict>(&contents).map_err(|_| INVALID)?;
    if actual != expected {
        return Err(INVALID.into());
    }
    Ok(contents)
}
fn nodenv_edit(
    p: &Proposal,
    row: &Entry,
    original: &str,
    current: &str,
    translated: usize,
) -> Result<LiteralOutcome, String> {
    let old = row.current_value.as_deref().ok_or(INVALID)?;
    let next = p.value.as_deref().ok_or(INVALID)?;
    let anchor = row.native_literal_offset.ok_or(INVALID)?;
    if row.name != "node"
        || row.file != ".node-version"
        || row.datasource != "node-version"
        || row.ordinal != 0
        || row.dep_type.is_some()
        || p.new_name.is_some()
        || p.digest.is_some()
        || !matches!(p.kind, "patch" | "minor" | "major")
        || super::stable(old).is_none()
        || super::stable(next).is_none()
        || original != format!("{old}\n")
        || current != original
        || anchor != 0
        || translated != 0
    {
        return Err(INVALID.into());
    }
    splice(current, 0..old.len(), next)
}
fn regex_edit(
    p: &Proposal,
    row: &Entry,
    original: &str,
    current: &str,
    translated: usize,
) -> Result<LiteralOutcome, String> {
    let old = row.current_value.as_deref().ok_or(INVALID)?;
    let next = p.value.as_deref().ok_or(INVALID)?;
    let literal = row.replace_string.as_deref().ok_or(INVALID)?;
    let anchor = row.native_literal_offset.ok_or(INVALID)?;
    if row.name != "jdx/jactionlint"
        || row.file != ".github/workflows/workflow-lint.yml"
        || row.datasource != "github-releases"
        || row.ordinal != 0
        || old != "v2.3.0"
        || p.digest.is_some()
        || release_metadata::node_rank(next).is_none_or(|v| !v.pre.is_empty())
    {
        return Err(INVALID.into());
    }
    let prefix = "# renovate: datasource=github-releases depName=jdx/jactionlint\n          JACTIONLINT_VERSION: ";
    if literal != format!("{prefix}{old}\n") {
        return Err(INVALID.into());
    }
    let start = anchor.checked_sub(prefix.len()).ok_or(INVALID)?;
    let current_start = translated.checked_sub(prefix.len()).ok_or(INVALID)?;
    if only_occurrence(original, literal)? != start
        || only_occurrence(current, literal)? != current_start
    {
        return Err(INVALID.into());
    }
    let next_prefix = match (p.kind, p.new_name.as_deref()) {
        ("replacement", Some("jdx/arbitre")) if next == "v3.0.0" => {
            prefix.replace("jdx/jactionlint", "jdx/arbitre")
        }
        ("minor" | "major" | "patch", None) => prefix.to_owned(),
        _ => return Err(INVALID.into()),
    };
    splice(
        current,
        current_start..current_start.checked_add(literal.len()).ok_or(INVALID)?,
        &format!("{next_prefix}{next}\n"),
    )
}

fn review_branch(
    b: &Branch,
    candidate: &complete_tree_candidate::Report,
    files: &BTreeMap<String, String>,
) -> Result<LiteralBranch, String> {
    if b.member_indices.is_empty() || !b.finite_membership_complete {
        return Err(INVALID.into());
    }
    let mut steps = vec![];
    let mut changed: BTreeMap<&str, String> = BTreeMap::new();
    let mut offsets: BTreeMap<&str, Offsets> = BTreeMap::new();
    let mut held = vec![];
    let mut complete = true;
    for &index in &b.member_indices {
        let p = candidate.flattened.get(index).ok_or(INVALID)?;
        let mut step = Step::new(p);
        if p.source_branch_name != b.name || p.executable {
            return Err(INVALID.into());
        }
        let original = files.get(&p.file).ok_or(INVALID)?;
        if p.kind == "lockFileMaintenance" {
            if p.manager != "npm"
                || !matches!(p.file.as_str(), "package.json" | "pnpm-workspace.yaml")
                || p.occurrence_ordinal.is_some()
                || p.name.is_some()
                || p.dep_type.is_some()
                || p.value.is_some()
                || p.digest.is_some()
                || p.new_name.is_some()
            {
                return Err(INVALID.into());
            }
            held.push("held_lock_worker_not_invoked");
            steps.push(step);
            continue;
        }
        let mut rows = candidate.extraction.inventory.iter().filter(|r| {
            r.manager == p.manager && r.file == p.file && Some(r.ordinal) == p.occurrence_ordinal
        });
        let row = rows.next().ok_or(INVALID)?;
        if rows.next().is_some() || !same_occurrence(p, row) {
            return Err(INVALID.into());
        }
        let current = changed.get(p.file.as_str()).unwrap_or(original);
        step.before_sha256 = Some(digest(current));
        let next = if row.manager == "npm" {
            held.push("held_verified_lock_or_runtime_receipt_missing");
            npm_edit(p, row, current)?
        } else {
            let anchor = row.native_literal_offset.ok_or(INVALID)?;
            let offsets = offsets.entry(p.file.as_str()).or_default();
            let translated = offsets.translate(anchor).ok_or(INVALID)?;
            let outcome = match row.manager {
                "github-actions" => {
                    held.push("held_registry_digest_and_runtime_unverified");
                    edit_action(p, row, original, current, translated)?
                }
                "nodenv" => {
                    held.push("held_node_runtime_unverified");
                    nodenv_edit(p, row, original, current, translated)?
                }
                "regex" => {
                    held.push(if p.kind == "replacement" {
                        "held_regex_renamed_directive_but_old_tool_commands"
                    } else {
                        "held_registry_release_and_tool_runtime_unverified"
                    });
                    regex_edit(p, row, original, current, translated)?
                }
                _ => return Err(INVALID.into()),
            };
            match outcome {
                LiteralOutcome::Changed {
                    contents,
                    old_span,
                    new_len,
                } => {
                    offsets.accept(
                        original,
                        current,
                        (anchor, translated),
                        old_span,
                        new_len,
                        &contents,
                    )?;
                    contents
                }
                LiteralOutcome::HeldSourceLiteralEditFailed => {
                    step.status = "held_source_literal_edit_failed";
                    step.before_sha256 = None;
                    step.error_kind = Some("Error");
                    held.push("held_source_literal_edit_failed");
                    steps.push(step);
                    complete = false;
                    break;
                }
            }
        };
        if next == *current || next.len() > MAX_TEXT {
            return Err(INVALID.into());
        }
        step.status = "changed";
        step.after_sha256 = Some(digest(&next));
        changed.insert(&p.file, next);
        steps.push(step);
    }
    let mut changed_files = vec![];
    for (path, contents) in changed {
        let original = files.get(path).ok_or(INVALID)?;
        if original == &contents {
            return Err(INVALID.into());
        }
        changed_files.push(ChangedFile {
            path: path.to_owned(),
            before_sha256: digest(original),
            after_sha256: digest(&contents),
            contents,
        });
    }
    held.sort_unstable();
    held.dedup();
    Ok(LiteralBranch {
        branch: b.name.clone(),
        source_literal_sequence_complete: complete,
        steps,
        changed_files,
        lock_worker_executed: false,
        actual_registry_verified: false,
        artifact_complete: false,
        executable: false,
        operational_holds: held,
    })
}

/// Hash-only ordinary evidence for the two exact still-unsupported held
/// literal shapes. Never returns changed contents or a publication receipt.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct HeldLiteralFacts {
    source_branch: String,
    source_literal_sequence_complete: bool,
    steps: Vec<Step>,
    changed_files: Vec<HeldChangedFile>,
    operational_holds: Vec<&'static str>,
    lock_worker_executed: bool,
    actual_registry_verified: bool,
    artifact_complete: bool,
    executable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
struct HeldChangedFile {
    path: String,
    before_sha256: String,
    after_sha256: String,
}

pub(super) fn held_original_literal_facts(
    branch: &Branch,
    candidate: &complete_tree_candidate::Report,
    files: &BTreeMap<String, String>,
) -> Result<HeldLiteralFacts, String> {
    if branch.member_indices.len() != 1 {
        return Err(INVALID.into());
    }
    let literal = review_branch(branch, candidate, files)?;
    let [step] = literal.steps.as_slice() else {
        return Err(INVALID.into());
    };
    if step.file != ".github/workflows/workflow-lint.yml" {
        return Err(INVALID.into());
    }
    let verified = match branch.name.as_str() {
        "renovate/jdx-jactionlint-replacement" => {
            literal.source_literal_sequence_complete
                && literal.changed_files.len() == 1
                && step.manager == "regex"
                && step.kind == "replacement"
                && step.name.as_deref() == Some("jdx/jactionlint")
                && step.new_name.as_deref() == Some("jdx/arbitre")
                && step.new_value.as_deref() == Some("v3.0.0")
                && step.status == "changed"
                && literal
                    .operational_holds
                    .contains(&"held_regex_renamed_directive_but_old_tool_commands")
        }
        "renovate/github-actions-non-major-updates" => {
            !literal.source_literal_sequence_complete
                && literal.changed_files.is_empty()
                && step.manager == "github-actions"
                && step.kind == "pinDigest"
                && step.name.as_deref() == Some("ghcr.io/zizmorcore/zizmor")
                && step.new_value.as_deref() == Some("v1.30.0")
                && step.status == "held_source_literal_edit_failed"
                && step.error_kind == Some("Error")
                && literal
                    .operational_holds
                    .contains(&"held_source_literal_edit_failed")
        }
        _ => false,
    };
    if !verified {
        return Err(INVALID.into());
    }
    Ok(HeldLiteralFacts {
        source_branch: literal.branch,
        source_literal_sequence_complete: literal.source_literal_sequence_complete,
        steps: literal.steps,
        changed_files: literal
            .changed_files
            .into_iter()
            .map(|file| HeldChangedFile {
                path: file.path,
                before_sha256: file.before_sha256,
                after_sha256: file.after_sha256,
            })
            .collect(),
        operational_holds: literal.operational_holds,
        lock_worker_executed: false,
        actual_registry_verified: false,
        artifact_complete: false,
        executable: false,
    })
}

/// No source report, plan, arbitrary span or caller-owned preimage is accepted.
/// Failure to independently review all input candidates holds the entire stage.
pub fn inspect(request: complete_tree_candidate::Request) -> Result<Report, String> {
    Ok(inspect_with_files(request)?.0)
}

pub(super) fn inspect_with_files(
    request: complete_tree_candidate::Request,
) -> Result<(Report, BTreeMap<String, String>), String> {
    let (candidates, files) = complete_tree_candidate::inspect_with_files(request)?;
    let complete = candidates.finite_complete_tree_source_candidate_complete;
    let mut source_literal_artifact_witness = Vec::new();
    if complete {
        for b in &candidates.branches {
            source_literal_artifact_witness.push(review_branch(b, &candidates, &files)?);
        }
    }
    let all_source_literal_sequences_complete = complete
        && source_literal_artifact_witness
            .iter()
            .all(|b| b.source_literal_sequence_complete);
    Ok((
        Report {
            schema: 1,
            scope: "original_complete_tree_typed_literal_artifact_review",
            candidates,
            source_literal_artifact_witness,
            finite_complete_tree_literal_review_complete: complete,
            all_source_literal_sequences_complete,
            artifact_complete: false,
            executable: false,
        },
        files,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn translated_offsets_preserve_disjoint_occurrences() -> Result<(), String> {
        let original = "a-a-a";
        let mut offsets = Offsets::default();
        offsets.accept(original, original, (4, 4), 4..5, 3, "a-a-bbb")?;
        assert_eq!(offsets.translate(2), Some(2));
        offsets.accept(original, "a-a-bbb", (0, 0), 0..1, 2, "cc-a-bbb")?;
        assert_eq!(offsets.translate(2), Some(3));
        assert_eq!(offsets.translate(4), None);
        assert!(
            offsets
                .accept(original, "cc-a-bbb", (2, 3), 3..4, 1, "xx-d-bbb")
                .is_err()
        );
        offsets.accept(original, "cc-a-bbb", (2, 3), 3..4, 1, "cc-d-bbb")?;
        assert_eq!(offsets.translate(2), None);
        Ok(())
    }
    #[test]
    fn offset_overflow_overlap_and_duplicate_literals_fail_closed() {
        let offsets = Offsets(vec![(0..1, usize::MAX)]);
        assert_eq!(offsets.translate(2), None);
        assert!(only_occurrence("xx", "x").is_err());
        assert!(only_occurrence("α", "x").is_err());
    }
}
