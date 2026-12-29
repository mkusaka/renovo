//! Resolve matchDepTypes from the exact same literal spans used for edits.
//! One collapsed dependency may represent more than one occurrence.
use super::{actions_manifest, walk_actions, workflow};
use crate::Dependency;
use std::collections::{BTreeMap, btree_map::Entry};

#[derive(Default)]
pub(crate) struct Index<'a>(BTreeMap<&'a str, Vec<Occurrence<'a>>>);

struct Occurrence<'a> {
    source: &'static str,
    name: String,
    current: &'a str,
    kind: &'static str,
}

impl Occurrence<'_> {
    fn key(&self) -> (&str, &str, &str) {
        (self.source, &self.name, self.current)
    }
}

impl<'a> Index<'a> {
    pub(crate) fn lookup(
        &mut self,
        dep: &'a Dependency,
        files: Option<&'a BTreeMap<String, String>>,
    ) -> Result<&'static str, String> {
        let index = match self.0.entry(&dep.file) {
            Entry::Occupied(found) => found.into_mut(),
            Entry::Vacant(slot) => {
                let content = files
                    .and_then(|all| all.get(&dep.file))
                    .ok_or("dependency type requires the original action file")?;
                slot.insert(scan(&dep.file, content)?)
            }
        };
        let key = (
            dep.datasource.as_str(),
            dep.name.as_str(),
            dep.current.as_str(),
        );
        let start = index.partition_point(|item| item.key() < key);
        let mut matches = index[start..].iter().take_while(|item| item.key() == key);
        let first = matches
            .next()
            .ok_or("dependency type unavailable for this action declaration")?;
        if matches.any(|item| item.kind != first.kind) {
            return Err("ambiguous action dependency type".into());
        }
        Ok(first.kind)
    }
}

fn scan<'a>(file: &str, content: &'a str) -> Result<Vec<Occurrence<'a>>, String> {
    if !(workflow(file) || actions_manifest::matches(file)) {
        return Err("invalid action dependency type scope".into());
    }
    let mut items = Vec::new();
    walk_actions(file, content, |binding, _, span| {
        items.push(Occurrence {
            source: binding.source,
            name: binding.name.into(),
            current: &content[span],
            kind: binding.kind,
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
