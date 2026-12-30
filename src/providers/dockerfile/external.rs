//! References in leading build options, never in command text or paths.
use super::image_pin;
use regex::Regex;
use std::sync::LazyLock;

const INVALID: &str = "unsupported Dockerfile image option";
static TAGGED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^([a-z0-9_./-]+(?::[0-9]+/[a-z0-9_./-]+)?):(v?[0-9][a-z0-9._-]*)$")
        .expect("Dockerfile external image pattern")
});

pub(super) fn pin(source: &str) -> Option<(&str, &str)> {
    let captures = TAGGED.captures(source)?;
    let tag = captures.get(2)?.as_str();
    image_pin(tag).then_some((captures.get(1)?.as_str(), tag))
}

pub(super) fn reference(line: &str) -> Result<Option<&str>, &'static str> {
    let mut parts = line.split_ascii_whitespace().peekable();
    let Some(op) = parts.next() else {
        return Ok(None);
    };
    let copy = op.eq_ignore_ascii_case("copy");
    if !copy && !op.eq_ignore_ascii_case("run") {
        return Ok(None);
    }
    // A sole cache mount without a source never contributes a registry
    // dependency. Keep other flags on the existing strict parsing path.
    if !copy
        && let Some(target) = parts
            .peek()
            .and_then(|word| word.strip_prefix("--mount=type=cache,target=/"))
        && target.split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        })
    {
        return match parts.nth(1) {
            Some(command) if !command.starts_with("--") => Ok(None),
            _ => Err(INVALID),
        };
    }
    let mut source = None;
    while let Some(flag) = parts.next_if(|word| word.starts_with("--")) {
        // An escaped or quoted token may hide the true end of a flag.
        if flag == "--" || flag.contains(['"', '\'', '\\', '`']) {
            return Err(INVALID);
        }
        let (name, value) = flag.split_once('=').unwrap_or((flag, ""));
        let candidate = if copy && name.eq_ignore_ascii_case("--from") {
            value
        } else if !copy && name.eq_ignore_ascii_case("--mount") {
            let mut fields = value.split(',').filter_map(|kv| kv.strip_prefix("from="));
            let first = fields.next().ok_or(INVALID)?;
            if fields.next().is_some() {
                return Err(INVALID);
            }
            first
        } else {
            continue;
        };
        if candidate.is_empty() || source.replace(candidate).is_some() {
            return Err(INVALID);
        }
    }
    if source.is_some() && parts.nth(usize::from(copy)).is_none() {
        return Err(INVALID);
    }
    Ok(source)
}
