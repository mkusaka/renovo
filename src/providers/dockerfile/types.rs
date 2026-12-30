//! Resolve Dockerfile roles in instruction order. ARG edits use declaration
//! offsets, which need not be in the same order as the consuming FROM lines.
use super::{IMAGE, external, stage_lines, stages, syntax};
use crate::providers::declaration_index::Occurrence;
use std::collections::{BTreeMap, BTreeSet};

const INVALID: &str = "unsupported Dockerfile dependency type context";

pub(in crate::providers) fn scan(content: &str) -> Result<Vec<Occurrence<'_>>, String> {
    let mut pins = BTreeMap::new();
    let mut arguments = BTreeMap::new();
    // Apply every extraction guard, including single-use ARG validation,
    // mixed image tag refusal, duplicate stage aliases and heredocs.
    stages(content, |name, span| {
        let tag = &content[span.clone()];
        if pins.insert(name, tag).is_some_and(|old| old != tag) {
            return Err("mixed Dockerfile stage tags".into());
        }
        let before = &content[..span.start];
        if let Some(prefix) = before.strip_suffix('"').unwrap_or(before).strip_suffix('=') {
            let key = prefix.split_ascii_whitespace().next_back().ok_or(INVALID)?;
            arguments.insert(key, (name, tag));
        }
        Ok(())
    })?;
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut aliases = BTreeSet::new();
    let mut order = Vec::new();
    let mut count = 0;
    for line in stage_lines(content) {
        let line = line.trim_end_matches('\n');
        let text = line.trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        if text.ends_with(['\\', '`']) {
            return Err(INVALID.into());
        }
        let mut parts = text.split_ascii_whitespace();
        let directive = parts.next().ok_or(INVALID)?;
        if directive.eq_ignore_ascii_case("from") {
            if let Some(caps) = IMAGE.captures(line) {
                let name = caps.get(1).ok_or(INVALID)?.as_str();
                let tag = caps.get(2).ok_or(INVALID)?.as_str();
                let current = *pins.get(name).ok_or(INVALID)?;
                if let Some(key) = tag.strip_prefix('$') {
                    let key = key.trim_matches(['{', '}']);
                    if arguments.get(key) != Some(&(name, current)) {
                        return Err(INVALID.into());
                    }
                } else if tag != current {
                    return Err(INVALID.into());
                }
                order.push(name);
                if let Some(alias) = caps.get(3)
                    && !aliases.insert(alias.as_str())
                {
                    return Err(INVALID.into());
                }
            } else {
                // Neither scratch nor a reference to an earlier stage creates
                // a registry dependency. Do not guess about other FROM forms.
                let source = parts.next().ok_or(INVALID)?;
                if source != "scratch" && !aliases.contains(source) {
                    return Err(INVALID.into());
                }
                if let Some(keyword) = parts.next() {
                    let alias = parts.next().ok_or(INVALID)?;
                    if !keyword.eq_ignore_ascii_case("as")
                        || !alias
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                        || !aliases.insert(alias)
                        || parts.next().is_some()
                    {
                        return Err(INVALID.into());
                    }
                }
            }
            count += 1;
        } else if let Some(source) = external::reference(line)? {
            let numeric = directive.eq_ignore_ascii_case("copy")
                && source.bytes().all(|b| b.is_ascii_digit())
                && source.parse::<usize>().is_ok_and(|n| n < count);
            if aliases.contains(source) || numeric {
                continue;
            }
            let (name, tag) = external::pin(source).ok_or(INVALID)?;
            if count == 0 || pins.get(name) != Some(&tag) {
                return Err(INVALID.into());
            }
            order.push(name);
        }
    }
    let frontend = syntax(content).map(|(name, _)| name);
    let final_name = order.pop();
    if final_name.is_none() && frontend.is_none() {
        return Err(INVALID.into());
    }
    if final_name.is_some_and(|name| order.contains(&name)) {
        // A single native update would rewrite occurrences in two roles.
        return Err("ambiguous Dockerfile image role".into());
    }
    Ok(pins
        .into_iter()
        .map(|(name, current)| Occurrence {
            source: "docker",
            name: name.into(),
            current,
            kind: Some(if Some(name) == frontend {
                "syntax"
            } else if Some(name) == final_name {
                "final"
            } else {
                "stage"
            }),
            alias: None,
            promoted: false,
        })
        .collect())
}
