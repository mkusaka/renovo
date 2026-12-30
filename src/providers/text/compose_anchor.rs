//! One image or settings fragment shared by literal service merges.
use super::{compose_code, compose_image, service_name};
use crate::providers::Hit;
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

fn setting(line: &str) -> bool {
    matches!(
        line,
        "  restart: always" | "  restart: unless-stopped" | "  restart: on-failure"
    ) || line.strip_prefix("  command: ").is_some_and(|command| {
        !command.is_empty()
            && command
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b" ._/-".contains(&c))
    })
}

fn literal(file: &str, content: &str, start: usize, line: &str, prefix: &str) -> Option<Hit> {
    let raw = line.strip_prefix(prefix)?.trim_start();
    compose_image(file, content, raw, start + line.len())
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
    let mut hits = Vec::new();
    let mut has_setting = false;
    while let Some((start, line)) = lines.next_if(|(_, text)| text.starts_with("  ")) {
        if !has_setting && setting(line) {
            has_setting = true;
        } else if hits.is_empty() {
            hits.push(literal(file, content, start, line, "  image: ")?);
        } else {
            return None;
        }
    }
    let shared_image = !hits.is_empty();
    if !shared_image && !has_setting {
        return None;
    }
    if lines.next()?.1 != "services:" {
        return None;
    }
    let mut merged = false;
    let mut services = BTreeSet::new();
    while let Some((_, header)) = lines.next() {
        let name = service_name(header.strip_prefix("  ")?)?;
        if !services.insert(name) {
            return None;
        }
        let merge = |(_, text): &(usize, &str)| text.strip_prefix("    <<: *") == Some(anchor);
        let inherits = lines.next_if(merge).is_some();
        merged |= inherits;
        if !inherits || !shared_image {
            let (start, line) = lines.next()?;
            hits.push(literal(file, content, start, line, "    image: ")?);
            if !inherits && !shared_image {
                merged |= lines.next_if(merge).is_some();
            }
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
