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

/// Consume every non-comment line. No unexamined alias, override or
/// implicit local build can acquire the same edit through this fragment.
pub(super) fn locate(file: &str, content: &str) -> Option<Hit> {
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
    let (value, quote) = scalar(line.strip_prefix("  image: ")?.trim_start())?;
    let caps = COMPOSE_IMAGE.captures(value)?;
    if !image_pin(&caps[2]) || lines.next()?.1 != "services:" {
        return None;
    }
    let mut services = BTreeSet::new();
    while let Some((_, header)) = lines.next() {
        let name = service_name(header.strip_prefix("  ")?)?;
        if !services.insert(name) || lines.next()?.1.strip_prefix("    <<: *")? != anchor {
            return None;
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
    let end = start + line.len() - quote;
    (!services.is_empty()).then(|| {
        hit(
            file,
            content,
            ("docker-compose", "docker"),
            &caps[1],
            end - caps[2].len()..end,
        )
    })
}
