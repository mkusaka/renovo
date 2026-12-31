//! Exact byte-bound original workflow literal proposals.
//! This adapter never writes a file or authorizes a workflow/image.
use super::{
    INVALID, complete_tree_artifact::LiteralOutcome, complete_tree_candidate::Proposal,
    complete_tree_source::Entry, stable,
};
use crate::providers::{WorkflowLiteral, workflow_literals};
use std::ops::Range;

fn canonical_digest(value: &str, size: usize) -> bool {
    value.len() == size
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

fn version_tag(value: &str) -> bool {
    value.strip_prefix('v').and_then(stable).is_some()
}

/// Enumerate action references exactly as the first extraction pass does.
/// Input/service/runner rows do not consume an action occurrence ordinal.
fn action_span(
    text: &str,
    ordinal: usize,
    name: &str,
    value: &str,
    offset: usize,
) -> Result<Range<usize>, String> {
    let mut index = 0;
    let mut found = None;
    workflow_literals(text, |literal, observed, range| {
        if let WorkflowLiteral::Action {
            repository,
            reference,
        } = literal
        {
            if index == ordinal {
                if repository != name
                    || reference != name
                    || observed != value
                    || range.start != offset
                {
                    return Err(INVALID.into());
                }
                found = Some(range);
            }
            index += 1;
        }
        Ok(())
    })?;
    found.ok_or_else(|| INVALID.into())
}

fn exact_span(
    text: &str,
    offset: usize,
    prefix: &str,
    literal: &str,
) -> Result<Range<usize>, String> {
    let start = offset.checked_sub(prefix.len()).ok_or(INVALID)?;
    let end = start.checked_add(literal.len()).ok_or(INVALID)?;
    if !literal.starts_with(prefix) || text.get(start..end) != Some(literal) {
        return Err(INVALID.into());
    }
    Ok(start..end)
}

fn changed(text: &str, span: Range<usize>, next: &str) -> Result<LiteralOutcome, String> {
    let previous = text.get(span.clone()).ok_or(INVALID)?;
    if previous == next {
        return Err(INVALID.into());
    }
    let mut contents = String::with_capacity(
        text.len()
            .checked_sub(previous.len())
            .and_then(|size| size.checked_add(next.len()))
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

/// Check the known Docker action input in its own original workflow context.
/// Its Renovate literal is the tag alone, not an image reference with @digest.
fn docker_span(text: &str, offset: usize, current: &str) -> Result<Range<usize>, String> {
    let mut latest_action = None;
    workflow_literals(text, |literal, _, range| {
        if let WorkflowLiteral::Action {
            repository,
            reference,
        } = literal
            && range.start < offset
        {
            if repository != reference {
                return Err(INVALID.into());
            }
            latest_action = Some(repository.to_owned());
        }
        Ok(())
    })?;
    if latest_action.as_deref() != Some("zizmorcore/zizmor-action") {
        return Err(INVALID.into());
    }
    let end = offset.checked_add(current.len()).ok_or(INVALID)?;
    let range = offset..end;
    if text.get(range.clone()) != Some(current) {
        return Err(INVALID.into());
    }
    let line_start = text
        .get(..offset)
        .ok_or(INVALID)?
        .rfind('\n')
        .map_or(0, |i| i + 1);
    let line_end = text
        .get(end..)
        .ok_or(INVALID)?
        .find('\n')
        .map_or(text.len(), |i| end + i);
    if text.get(line_start..offset).ok_or(INVALID)?.trim_start() != "version: "
        || !text.get(end..line_end).ok_or(INVALID)?.is_empty()
    {
        return Err(INVALID.into());
    }
    Ok(range)
}

/// Translate the exact original occurrence, after the common coordinator
/// has independently bound the source bytes and earlier disjoint edit deltas.
pub(super) fn edit_action(
    proposal: &Proposal,
    row: &Entry,
    original: &str,
    current: &str,
    offset: usize,
) -> Result<LiteralOutcome, String> {
    if row.manager != "github-actions"
        || proposal.manager != row.manager
        || proposal.file != row.file
        || proposal.name.as_deref() != Some(row.name.as_str())
        || proposal.occurrence_ordinal != Some(row.ordinal)
        || proposal.native_literal_offset != row.native_literal_offset
        || proposal.current_value != row.current_value
        || proposal.current_digest != row.current_digest
        || proposal.replace_string != row.replace_string
        || proposal.replace_position != row.file_replace_position
        || proposal.dep_type.as_deref() != row.dep_type
        || proposal.datasource.as_deref() != Some(row.datasource.as_str())
        || proposal.new_name.is_some()
        || proposal.lockfile_update
        || row.extraction_skip.is_some()
        || !row.lookup_eligible
        || proposal.executable
    {
        return Err(INVALID.into());
    }
    let old_offset = row.native_literal_offset.ok_or(INVALID)?;
    let old_tag = row.current_value.as_deref().ok_or(INVALID)?;
    let new_tag = proposal.value.as_deref().ok_or(INVALID)?;
    let digest = proposal.digest.as_deref().ok_or(INVALID)?;
    match row.dep_type {
        Some("action") if row.datasource == "github-tags" => {
            if !matches!(
                row.name.as_str(),
                "actions/checkout"
                    | "actions/setup-node"
                    | "pnpm/action-setup"
                    | "zizmorcore/zizmor-action"
            ) || !matches!(
                proposal.kind,
                "major" | "minor" | "patch" | "pinDigest" | "digest"
            ) || !canonical_digest(digest, 40)
                || !(version_tag(new_tag) || (new_tag == "v1" && proposal.kind == "pinDigest"))
            {
                return Err(INVALID.into());
            }
            let old = row.current_digest.as_deref().unwrap_or(old_tag);
            if !(row.current_digest.is_some() && canonical_digest(old, 40)
                || (row.name == "actions/checkout" && old == "v1"))
            {
                return Err(INVALID.into());
            }
            let prefix = format!("{}@", row.name);
            let literal = row.replace_string.as_deref().ok_or(INVALID)?;
            let expected = if row.current_digest.is_some() {
                format!("{prefix}{old} # {old_tag}")
            } else {
                format!("{prefix}{old}")
            };
            if literal != expected {
                return Err(INVALID.into());
            }
            action_span(original, row.ordinal, &row.name, old, old_offset)?;
            action_span(current, row.ordinal, &row.name, old, offset)?;
            exact_span(original, old_offset, &prefix, literal)?;
            let span = exact_span(current, offset, &prefix, literal)?;
            let next = format!("{prefix}{digest} # {new_tag}");
            changed(current, span, &next)
        }
        Some("uses-with")
            if row.datasource == "docker"
                && row.name == "ghcr.io/zizmorcore/zizmor"
                && row.file == ".github/workflows/workflow-lint.yml"
                && row.ordinal == 8
                && old_tag == "v1.30.0"
                && row.current_digest.is_none()
                && row.replace_string.is_none()
                && version_tag(new_tag)
                && digest
                    .strip_prefix("sha256:")
                    .is_some_and(|value| canonical_digest(value, 64)) =>
        {
            docker_span(original, old_offset, old_tag)?;
            let span = docker_span(current, offset, old_tag)?;
            match proposal.kind {
                // The pinned source doAutoReplace fails for this exact
                // Docker input pin attempt. Do not fabricate a tag/digest edit.
                "pinDigest" if new_tag == old_tag => {
                    Ok(LiteralOutcome::HeldSourceLiteralEditFailed)
                }
                "major" | "minor" | "patch" => changed(current, span, new_tag),
                _ => Err(INVALID.into()),
            }
        }
        _ => Err(INVALID.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_source_actions_use_distinct_occurrence_spans() {
        let text = "jobs:\n  a:\n    steps:\n      - uses: actions/checkout@v1\n      - uses: actions/checkout@v1\n";
        let offsets = text.match_indices("v1").map(|(i, _)| i).collect::<Vec<_>>();
        assert_eq!(
            action_span(text, 0, "actions/checkout", "v1", offsets[0]).unwrap(),
            offsets[0]..offsets[0] + 2
        );
        assert_eq!(
            action_span(text, 1, "actions/checkout", "v1", offsets[1]).unwrap(),
            offsets[1]..offsets[1] + 2
        );
        assert!(action_span(text, 1, "actions/checkout", "v1", offsets[0]).is_err());
        assert!(action_span(text, 1, "actions/setup-node", "v1", offsets[1]).is_err());
        assert!(exact_span(text, offsets[0], "actions/checkout@", "actions/checkout@v2").is_err());
    }
}
