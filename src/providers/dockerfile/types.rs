//! Resolve Dockerfile roles in instruction order. ARG edits use declaration
//! offsets, which need not be in the same order as the consuming FROM lines.
use super::{ARG, IMAGE, LOCAL, WHOLE, external, stage_lines, stages, syntax};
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
        let line = content[..span.start]
            .rsplit_once('\n')
            .map_or(0, |(prefix, _)| prefix.len() + 1);
        let declaration = content[line..].split('\n').next().ok_or(INVALID)?;
        if let Some(caps) = ARG.captures(declaration.trim_start_matches('\u{feff}')) {
            let key = caps.get(1).ok_or(INVALID)?.as_str();
            arguments.insert(key, (name, tag, key == "IMAGE" || key.ends_with("_IMAGE")));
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
                    if arguments.get(key) != Some(&(name, current, false)) {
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
            } else if let Some(caps) = WHOLE.captures(line) {
                let key = caps[1].trim_matches(['{', '}']);
                let Some(&(name, _, true)) = arguments.get(key) else {
                    return Err(INVALID.into());
                };
                order.push(name);
                if let Some(alias) = caps.get(2)
                    && !aliases.insert(alias.as_str())
                {
                    return Err(INVALID.into());
                }
            } else {
                // Neither scratch nor a reference to an earlier stage creates
                // a registry dependency. Do not guess about other FROM forms.
                let local = LOCAL.captures(line).ok_or(INVALID)?;
                let source = local.get(1).ok_or(INVALID)?.as_str();
                if source != "scratch" && !aliases.contains(source) {
                    return Err(INVALID.into());
                }
                if let Some(alias) = local.get(2)
                    && !aliases.insert(alias.as_str())
                {
                    return Err(INVALID.into());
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
