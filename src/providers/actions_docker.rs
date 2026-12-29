//! Literal Docker references in action steps, manifests and workflow services.
use super::{image_pin, text::COMPOSE_IMAGE};
use regex::Regex;
use std::{ops::Range, sync::LazyLock};

static USES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r##"^ +(['"]?)docker://([^'"#\s]+)(['"]?)(?: +#.*)?$"##).expect("Docker action step")
});

static SERVICE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r##"^ +(['"]?)([^'"#\s]+)(['"]?)(?: +#.*)?$"##).expect("Workflow service image")
});

pub(super) fn service(value: &str, base: usize) -> Option<(&str, &str, Range<usize>)> {
    parse(SERVICE.captures(value)?, base)
}

pub(super) fn literal<'a>(
    field: &str,
    value: &'a str,
    base: usize,
) -> Option<(&'a str, &'a str, Range<usize>)> {
    let uses = USES.captures(value.strip_prefix(field)?)?;
    parse(uses, base + field.len())
}

fn parse(uses: regex::Captures<'_>, base: usize) -> Option<(&str, &str, Range<usize>)> {
    if uses[1] != uses[3] {
        return None;
    }
    let image = uses.get(2)?;
    let captures = COMPOSE_IMAGE.captures(image.as_str())?;
    let name = captures.get(1)?.as_str();
    let version = captures.get(2)?;
    if !image_pin(version.as_str())
        || name.len() > 255
        || name.bytes().any(|c| c.is_ascii_uppercase())
    {
        return None;
    }
    let mut parts = name.split('/');
    let first = parts.next()?;
    let host = if let Some((host, port)) = first.split_once(':') {
        if port.parse::<u16>().ok()? == 0 {
            return None;
        }
        host
    } else {
        first
    };
    if std::iter::once(host).chain(parts).any(|part| {
        part.contains(':')
            || !part.starts_with(|c: char| c.is_ascii_alphanumeric())
            || !part.ends_with(|c: char| c.is_ascii_alphanumeric())
    }) {
        return None;
    }
    let start = base + image.start() + version.start();
    Some((name, version.as_str(), start..start + version.len()))
}
