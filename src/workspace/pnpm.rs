//! Read only a literal packages list. Unrecognized YAML remains a marker
//! that blocks independent lock jobs, never an authorization to run pnpm.
use super::{Declaration, MAX_PATTERNS, MAX_RAW_PATTERN};

fn literal(item: &str) -> Option<&str> {
    let raw = item.trim();
    let quote = raw.chars().next().filter(|&c| matches!(c, '\'' | '"'));
    let value = if let Some(quote) = quote {
        raw.strip_prefix(quote)?.strip_suffix(quote)?
    } else {
        if raw.starts_with(['!', '*', '@', '?']) {
            return None;
        }
        raw
    };
    let path = value.strip_prefix('!').unwrap_or(value);
    if path.is_empty()
        || !path
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._@/*?+-".contains(&c))
    {
        return None;
    }
    Some(value)
}

fn patterns<'a>(items: impl Iterator<Item = &'a str>) -> Result<Option<Declaration>, String> {
    let mut members = Vec::new();
    let mut exclusions = false;
    for item in items {
        let Some(raw) = literal(item) else {
            return Ok(None);
        };
        if raw.len() > MAX_RAW_PATTERN || members.len() == MAX_PATTERNS {
            return Err("workspace declaration limit exceeded".into());
        }
        if raw.starts_with('!') {
            if members.is_empty() {
                return Ok(None);
            }
            exclusions = true;
        } else if exclusions {
            return Ok(None);
        }
        members.push(raw.to_owned());
    }
    Ok((!members.is_empty()).then_some(Declaration {
        members,
        pnpm: true,
        ..Declaration::default()
    }))
}

pub(super) fn read(source: &str) -> Result<Option<Declaration>, String> {
    let mut lines = source
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty() && !line.trim_start().starts_with('#'));
    let Some(value) = lines.next().and_then(|s| s.strip_prefix("packages:")) else {
        return Ok(None);
    };
    if value.is_empty() {
        let mut lines = lines.peekable();
        let prefix = match lines.peek() {
            Some(line) if line.starts_with("- ") => "- ",
            _ => "  - ",
        };
        let items = lines.map(|line| line.strip_prefix(prefix).unwrap_or_default());
        return patterns(items);
    }
    if !value.starts_with(' ') {
        return Ok(None);
    }
    let Some(list) = value.trim().strip_prefix('[') else {
        return Ok(None);
    };
    let Some(list) = list.strip_suffix(']') else {
        return Ok(None);
    };
    if lines.next().is_some() {
        return Ok(None);
    }
    patterns(list.split(','))
}
