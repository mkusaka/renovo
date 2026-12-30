//! A single image fragment shared exclusively by literal service merges.
use super::{COMPOSE_IMAGE, compose_code, scalar, service_name};
use crate::providers::{Hit, hit, image_pin};
use std::collections::BTreeSet;

fn identifier(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
}

fn variable(item: &str) -> bool {
    let Some((key, value)) = item.split_once('=') else {
        return false;
    };
    identifier(key)
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._/-".contains(&c))
}

fn literal(file: &str, content: &str, start: usize, line: &str, prefix: &str) -> Option<Hit> {
    let (value, quote) = scalar(line.strip_prefix(prefix)?.trim_start())?;
    let caps = COMPOSE_IMAGE.captures(value)?;
    if !image_pin(&caps[2]) {
        return None;
    }
    let end = start + line.len() - quote;
    Some(hit(
        file,
        content,
        ("docker-compose", "docker"),
        &caps[1],
        end - caps[2].len()..end,
    ))
}

/// Consume every non-comment line. No unexamined alias, override or
/// implicit local build can acquire the same edit through this fragment.
pub(super) fn locate(file: &str, content: &str) -> Option<Vec<Hit>> {
    let mut offset = 0;
    let mut lines = content
        .split_inclusive('\n')
        .filter_map(|line| {
            let start = offset;
            offset += line.len();
            let text = compose_code(line);
            (!text.is_empty()).then_some((start, text))
        })
        .peekable();
    let _ = lines.next_if(|(_, text)| *text == "---");
    let (key, anchor) = lines.next()?.1.split_once(": &")?;
    if !identifier(key.strip_prefix("x-")?) || !identifier(anchor) {
        return None;
    }
    let (start, line) = lines.next()?;
    let shared = literal(file, content, start, line, "  image: ")?;
    if lines.next()?.1 != "services:" {
        return None;
    }
    // Keep physical span order for a tag repeated by a direct service.
    // A merge consumes the shared declaration without adding another hit.
    let mut hits = vec![shared];
    let mut merged = false;
    let mut services = BTreeSet::new();
    while let Some((_, header)) = lines.next() {
        let name = service_name(header.strip_prefix("  ")?)?;
        if !services.insert(name) {
            return None;
        }
        let (start, line) = lines.next()?;
        if line.strip_prefix("    <<: *") == Some(anchor) {
            merged = true;
        } else {
            hits.push(literal(file, content, start, line, "    image: ")?);
        }
        let environment = lines.next_if(|(_, text)| *text == "    environment:");
        if environment.is_some() {
            if !variable(lines.next()?.1.strip_prefix("      - ")?) {
                return None;
            }
            while let Some((_, item)) = lines.next_if(|(_, text)| text.starts_with("      - ")) {
                if !variable(item.strip_prefix("      - ")?) {
                    return None;
                }
            }
        }
    }
    merged.then_some(hits)
}
