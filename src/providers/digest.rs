//! A reviewed, source-bound action commit substitution. This module has no
//! planner, credential, checkout, registry, or publication authority.
use super::{WorkflowLiteral, workflow_literals};
use sha2::{Digest, Sha256};

/// All values must be independently approved by the supervisor. The action
/// includes its complete subdirectory when the workflow specifies one.
pub struct Approval<'a> {
    pub file: &'a str,
    pub source_sha256: [u8; 32],
    pub action: &'a str,
    pub current: &'a str,
    pub next: &'a str,
    pub occurrences: usize,
}

fn commit(value: &str) -> bool {
    value.len() == 40
        && value.bytes().any(|b| b != b'0')
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn part(value: &str) -> bool {
    (1..=255).contains(&value.len())
        && !matches!(value, "." | "..")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

/// Replace only the approved object IDs. Descriptive comments remain intact.
/// A digest binds source bytes. It cannot authenticate a target repository,
/// commit, release or the provenance of this approval.
pub fn apply(file: &str, content: &str, approved: &Approval<'_>) -> Result<String, String> {
    substitute(file, content, approved, None)
}

/// The approval owns only the exact trailing tag. A recognized annotation
/// prefix stays byte-identical, and any trailing prose invalidates the match.
pub(crate) fn matches_annotation(comment: &str, tag: &str) -> bool {
    let Some(text) = comment.strip_prefix("# ") else {
        return false;
    };
    let text = text.trim_start_matches(' ');
    ["", "@", "pin @", "tag=", "renovate: tag="]
        .into_iter()
        .any(|prefix| text.strip_prefix(prefix) == Some(tag))
}

/// Require and replace an exact trailing version comment on every approved
/// occurrence. Both labels must be v-prefixed numeric tags of equal precision.
pub fn apply_annotated(
    file: &str,
    content: &str,
    approved: &Approval<'_>,
    current: &str,
    next: &str,
) -> Result<String, String> {
    let parse = |label: &str| label.strip_prefix('v').and_then(super::numeric_pin);
    let (old, precision) = parse(current).ok_or("invalid old version comment")?;
    let (new, target_precision) = parse(next).ok_or("invalid new version comment")?;
    if precision != target_precision || new <= old {
        return Err("version comment must advance at the same precision".into());
    }
    substitute(file, content, approved, Some((current, next)))
}

fn substitute(
    file: &str,
    content: &str,
    approved: &Approval<'_>,
    annotation: Option<(&str, &str)>,
) -> Result<String, String> {
    if file != approved.file
        || !super::workflow(file)
        || !file.strip_prefix(".github/workflows/").is_some_and(part)
        || content.len() > 16 * 1024 * 1024
        || !approved.action.contains('/')
        || !approved.action.split('/').all(part)
        || !commit(approved.current)
        || !commit(approved.next)
        || approved.current == approved.next
        || !(1..=1024).contains(&approved.occurrences)
    {
        return Err("invalid action commit approval".into());
    }
    let actual: [u8; 32] = Sha256::digest(content.as_bytes()).into();
    if actual != approved.source_sha256 {
        return Err("stale workflow source".into());
    }
    let mut output = String::with_capacity(content.len());
    let mut offset = 0;
    let mut count = 0;
    workflow_literals(content, |literal, version, span| {
        if let WorkflowLiteral::Action { reference, .. } = literal
            && reference == approved.action
        {
            count += 1;
            if version != approved.current || count > approved.occurrences {
                return Err("conflicting action commit reference".into());
            }
            output.push_str(&content[offset..span.start]);
            output.push_str(approved.next);
            offset = span.end;
            if let Some((old, new)) = annotation {
                let suffix = content[offset..]
                    .lines()
                    .next()
                    .unwrap_or("")
                    .trim_end_matches(' ');
                let comment = suffix
                    .strip_prefix(['\'', '"'])
                    .unwrap_or(suffix)
                    .trim_start_matches(' ');
                if !matches_annotation(comment, old) {
                    return Err("missing or conflicting version comment".into());
                }
                let end = offset + suffix.len();
                output.push_str(&content[offset..end - old.len()]);
                output.push_str(new);
                offset = end;
            }
        }
        Ok(())
    })?;
    if count != approved.occurrences {
        return Err("missing action commit reference".into());
    }
    output.push_str(&content[offset..]);
    Ok(output)
}
