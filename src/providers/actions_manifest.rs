//! Block-style action manifests. A manifest is never a workflow for digest approvals.
use super::{
    ActionRef, WorkflowLiteral, action_pin, action_reference, actions_docker, text::scalar,
};
use std::ops::Range;

pub(super) fn matches(file: &str) -> bool {
    let path = file.strip_prefix(".github/actions/").unwrap_or(file);
    (path != file || !path.contains('/'))
        && path
            .split('/')
            .all(|part| !matches!(part, "" | "." | "..") && !part.contains('\\'))
        && matches!(path.rsplit('/').next(), Some("action.yml" | "action.yaml"))
}

pub(super) fn scan(
    content: &str,
    record: &mut impl FnMut(ActionRef<'_>, &str, Range<usize>) -> Result<(), String>,
) -> Result<(), String> {
    let mut runs = false;
    let mut seen_runs = false;
    let mut using = None;
    let mut steps = None;
    let mut image = None;
    let mut end = content.len();
    let mut offset = 0;
    for line in content.split_inclusive('\n') {
        let base = offset;
        offset += line.len();
        let text = line.trim_end();
        if text.is_empty() || text.trim_start().starts_with('#') {
            continue;
        }
        let code = text
            .split_once(" #")
            .map_or(text, |(before, _)| before.trim_end());
        if !text.starts_with(' ') {
            if runs {
                end = end.min(base);
                runs = false;
            }
            if code == "runs:" {
                if seen_runs {
                    return Err("duplicate action runs".into());
                }
                runs = true;
                seen_runs = true;
            } else if code.starts_with("runs:")
                || code.starts_with("jobs:")
                || !code.split_once(':').is_some_and(|(key, _)| {
                    matches!(
                        key,
                        "name" | "description" | "author" | "inputs" | "outputs" | "branding"
                    )
                })
            {
                return Err("unsupported action document".into());
            }
        } else if runs && !text.starts_with("   ") {
            if steps.is_some() && end == content.len() {
                end = base;
            }
            if let Some(value) = code.strip_prefix("  using: ") {
                if using
                    .replace(scalar(value.trim()).ok_or("invalid action runtime")?.0)
                    .is_some()
                {
                    return Err("duplicate action runtime".into());
                }
            } else if code == "  steps:" {
                if steps.replace(offset).is_some() {
                    return Err("duplicate action steps".into());
                }
            } else if code.starts_with("  image: ") {
                if image.replace((text.trim_start(), base + 2)).is_some() {
                    return Err("duplicate action image".into());
                }
            } else if !code
                .strip_prefix("  ")
                .and_then(|field| field.split_once(':'))
                .is_some_and(|(key, _)| {
                    matches!(
                        key,
                        "main"
                            | "pre"
                            | "post"
                            | "pre-if"
                            | "post-if"
                            | "entrypoint"
                            | "pre-entrypoint"
                            | "post-entrypoint"
                            | "args"
                            | "env"
                    )
                })
            {
                return Err("unsupported action field".into());
            }
        }
    }
    match (using, steps, image) {
        (Some("composite"), Some(start), None) => scan_steps(&content[start..end], start, record)?,
        (Some("docker"), None, Some((raw, base))) => {
            if let Some((name, tag, span)) = actions_docker::literal("image:", raw, base) {
                record(ActionRef::image(name, "docker"), tag, span)?;
            }
        }
        (Some("docker" | "composite"), _, _) => return Err("inconsistent action runtime".into()),
        _ => {}
    }
    Ok(())
}

fn scan_steps(
    content: &str,
    mut offset: usize,
    record: &mut impl FnMut(ActionRef<'_>, &str, Range<usize>) -> Result<(), String>,
) -> Result<(), String> {
    let mut in_step = false;
    let mut uses = false;
    let mut run = false;
    for line in content.split_inclusive('\n') {
        let base = offset + 6;
        offset += line.len();
        let text = line.trim_end();
        if text.is_empty() || text.trim_start().starts_with('#') {
            continue;
        }
        let value = if let Some(value) = text.strip_prefix("    - ") {
            in_step = true;
            uses = false;
            run = false;
            value
        } else if let Some(value) = text.strip_prefix("      ")
            && in_step
        {
            if value.starts_with(' ') {
                continue;
            }
            value
        } else {
            return Err("unsupported composite step layout".into());
        };
        let (key, _) = value.split_once(':').ok_or("unsupported composite step")?;
        if key.trim() != key || key.starts_with(['\'', '"', '{', '[']) {
            return Err("unsupported composite step key".into());
        }
        match key {
            "run" if uses || run => return Err("conflicting action step".into()),
            "run" => run = true,
            "uses" => {
                if uses || run {
                    return Err("conflicting action step".into());
                }
                uses = true;
                if let Some((name, tag, span)) = actions_docker::literal("uses:", value, base) {
                    record(ActionRef::image(name, "docker"), tag, span)?;
                } else if let Some((
                    WorkflowLiteral::Action {
                        repository,
                        reference,
                    },
                    tag,
                    span,
                )) = action_reference(value, base)
                    && action_pin(tag)
                    && reference.split('/').all(|p| !matches!(p, "" | "." | ".."))
                {
                    record(ActionRef::tag(repository, reference), tag, span)?;
                }
            }
            _ => {}
        }
    }
    Ok(())
}
