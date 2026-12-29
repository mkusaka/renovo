//! Literal single-line FROM declarations. No Dockerfile evaluation.
use super::{Hit, hit, image_pin};
use regex::Regex;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    sync::LazyLock,
};

static IMAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^[ \t]*FROM[ \t]+(?:--platform=(?:[a-z0-9_./-]+|\$[a-z_][a-z0-9_]*|\$\{[a-z_][a-z0-9_]*\})[ \t]+)?([a-z0-9_./-]+(?::[0-9]+/[a-z0-9_./-]+)?):(v?[0-9][a-z0-9._-]*)(?:[ \t]+AS[ \t]+([a-z0-9_.-]+))?[ \t]*\r?$")
        .expect("Dockerfile pattern")
});

fn stages<'a>(
    content: &'a str,
    mut visit: impl FnMut(&'a str, Range<usize>) -> Result<(), String>,
) -> Result<(), String> {
    let mut offset = 0;
    let mut continued = false;
    let mut aliases = BTreeSet::new();
    for line in content.split_inclusive('\n') {
        let base = offset;
        offset += line.len();
        let instruction = line.trim();
        if instruction.is_empty() || instruction.starts_with('#') {
            continue;
        }
        // An embedded script can contain arbitrary text that looks like
        // another stage. Reject the whole file until we parse heredoc bodies.
        if line.contains("<<") {
            return Err("Dockerfile heredocs are unsupported".into());
        }
        let continuation = continued;
        continued = instruction.ends_with(['\\', '`']);
        if continuation || continued {
            continue;
        }
        if let Some(captures) = IMAGE.captures(line.trim_end_matches('\n')) {
            if let Some(alias) = captures.get(3)
                && !aliases.insert(alias.as_str().to_ascii_lowercase())
            {
                return Err("duplicate Dockerfile stage name".into());
            }
            let name = captures.get(1).ok_or("missing image")?.as_str();
            let tag = captures.get(2).ok_or("missing tag")?;
            if image_pin(tag.as_str()) {
                visit(name, base + tag.start()..base + tag.end())?;
            }
        }
    }
    Ok(())
}

pub(super) fn locate(file: &str, content: &str) -> Result<Vec<Hit>, String> {
    let mut tags = BTreeMap::new();
    let mut hits = Vec::new();
    stages(content, |name, span| {
        let tag = &content[span.clone()];
        match tags.insert(name, tag) {
            Some(previous) if previous != tag => return Err("mixed Dockerfile stage tags".into()),
            Some(_) => {}
            None => hits.push(hit(file, content, ("dockerfile", "docker"), name, span)),
        }
        Ok(())
    })?;
    Ok(hits)
}

/// Called after exact identity and tag validation. Stream unchanged bytes
/// once, even if a tag grows and later source offsets would otherwise move.
pub(super) fn rewrite(
    content: &str,
    image: &str,
    current: &str,
    prefix: &str,
    next: &str,
) -> Result<String, String> {
    let mut out = String::with_capacity(content.len());
    let mut offset = 0;
    stages(content, |name, span| {
        if name == image && &content[span.clone()] == current {
            out.push_str(&content[offset..span.start + prefix.len()]);
            out.push_str(next);
            offset = span.end;
        }
        Ok(())
    })?;
    if offset == 0 {
        return Err("missing Dockerfile stage".into());
    }
    out.push_str(&content[offset..]);
    Ok(out)
}
