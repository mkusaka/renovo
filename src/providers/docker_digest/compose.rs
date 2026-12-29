//! Single-service Compose subset. Parse the entire supported structure before
//! locating one literal image. This is deliberately not a general YAML reader.
use super::{INVALID, LIMIT, NAME, digest, tags};
use std::collections::BTreeSet;

fn key(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
}

fn plain(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"/._-,".contains(&c))
        && !matches!(s, "-" | "..." | "---")
}

struct Pin<'a> {
    before: &'a str,
    value: &'a str,
    after: &'a str,
    name: &'a str,
    tag: &'a str,
    digest: &'a str,
}

fn pin(source: &str) -> Option<Pin<'_>> {
    if source.len() > LIMIT {
        return None;
    }
    let mut services = false;
    let mut service = false;
    let mut volumes = false;
    let mut properties = BTreeSet::new();
    let mut env = BTreeSet::new();
    let mut names = BTreeSet::new();
    let mut section = "";
    let mut result = None;
    let mut offset = 0;
    for raw in source.split_inclusive('\n') {
        let line = raw.strip_suffix('\n').unwrap_or(raw);
        let line = line
            .strip_suffix('\r')
            .unwrap_or(line)
            .trim_end_matches(' ');
        let end = offset + line.len();
        offset += raw.len();
        if line.chars().any(char::is_control) {
            return None;
        }
        let text = line.trim_start_matches(' ');
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        match line.len() - text.len() {
            0 if !services && text == "services:" => services = true,
            0 if service && !volumes && text == "volumes:" => volumes = true,
            2 if services && !service && key(text.strip_suffix(':')?) => service = true,
            2 if volumes => {
                let name = text.strip_suffix(':')?;
                if !key(name) || names.len() >= 256 || !names.insert(name) {
                    return None;
                }
            }
            4 if service && !volumes => {
                let (property, rest) = text.split_once(':')?;
                if !properties.insert(property) {
                    return None;
                }
                section = property;
                match property {
                    "image" => {
                        let raw = rest.strip_prefix(' ')?;
                        let (value, quotes) = super::super::text::scalar(raw)?;
                        let (image, hash) = value.split_once('@')?;
                        let (name, tag) = image.split_once(':')?;
                        if !digest(hash)
                            || name.len() > 255
                            || !NAME.is_match(name)
                            || !tags(tag, tag)
                        {
                            return None;
                        }
                        let end = end - quotes;
                        result = Some(Pin {
                            before: &source[..end - value.len()],
                            value,
                            after: &source[end..],
                            name,
                            tag,
                            digest: hash,
                        });
                    }
                    "container_name" if key(rest.strip_prefix(' ')?) => {}
                    "environment" | "ports" | "volumes" if rest.is_empty() => {}
                    _ => return None,
                }
            }
            6 if service && !volumes => match section {
                "environment" => {
                    let (name, value) = text.split_once(": ")?;
                    if !key(name) || !plain(value) || env.len() >= 256 || !env.insert(name) {
                        return None;
                    }
                }
                "ports" | "volumes" => {
                    let (value, _) = super::super::text::scalar(text.strip_prefix("- ")?)?;
                    let (a, b) = value.split_once(':')?;
                    if !plain(a) || !plain(b) {
                        return None;
                    }
                }
                _ => return None,
            },
            _ => return None,
        }
    }
    result
}

pub(super) fn preview(
    source: &str,
    expected: &str,
    target: &str,
    count: usize,
) -> Result<String, &'static str> {
    let image = pin(source).ok_or(INVALID)?;
    if count != 1
        || image.value != expected
        || image.before.len() + image.after.len() + target.len() > LIMIT
    {
        return Err(INVALID);
    }
    Ok(format!("{}{}{}", image.before, target, image.after))
}

/// Compare already-recorded files without granting approval or constructing
/// a new source. The registry origin and tag binding remain unverified.
pub fn compose_history_matches(before: &str, after: &str) -> bool {
    let (Some(old), Some(new)) = (pin(before), pin(after)) else {
        return false;
    };
    old.before == new.before
        && old.after == new.after
        && old.name == new.name
        && old.digest != new.digest
        && tags(old.tag, new.tag)
}
