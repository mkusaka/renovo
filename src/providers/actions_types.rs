//! Resolve matchDepTypes from the exact same literal spans used for edits.
//! One collapsed dependency may represent more than one occurrence.
use super::declaration_index::Occurrence;
use super::{actions_manifest, walk_actions, workflow};

pub(super) fn scan<'a>(file: &str, content: &'a str) -> Result<Vec<Occurrence<'a>>, String> {
    if !(workflow(file) || actions_manifest::matches(file)) {
        return Err("invalid action dependency type scope".into());
    }
    let mut items = Vec::new();
    walk_actions(file, content, |binding, _, span| {
        items.push(Occurrence {
            source: binding.source,
            name: binding.name.into(),
            current: &content[span],
            kind: Some(binding.kind),
            alias: None,
            promoted: false,
        });
        Ok(())
    })?;
    items.sort_unstable_by(|a, b| a.key().cmp(&b.key()));
    if items.windows(2).any(|pair| {
        let [a, b] = pair else { return false };
        a.source == b.source && a.name == b.name && a.current != b.current
    }) {
        return Err("mixed workflow versions for one dependency".into());
    }
    Ok(items)
}
