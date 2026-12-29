//! Resolve matchDepTypes from the exact same literal spans used for edits.
//! One collapsed dependency may represent more than one occurrence.
use super::{actions, actions_manifest, workflow};
use crate::Dependency;
use std::collections::{BTreeMap, btree_map::Entry};

#[derive(Default)]
pub(crate) struct Index<'a>(BTreeMap<&'a str, Vec<Occurrence>>);

struct Occurrence {
    source: String,
    name: String,
    current: String,
    kind: &'static str,
}

impl Occurrence {
    fn key(&self) -> (&str, &str, &str) {
        (&self.source, &self.name, &self.current)
    }
}

impl<'a> Index<'a> {
    pub(crate) fn lookup(
        &mut self,
        dep: &'a Dependency,
        files: Option<&BTreeMap<String, String>>,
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

fn scan(file: &str, content: &str) -> Result<Vec<Occurrence>, String> {
    if !(workflow(file) || actions_manifest::matches(file)) {
        return Err("invalid action dependency type scope".into());
    }
    let mut items = Vec::new();
    actions(file, content, |source, name, current, span| {
        let kind = match (source, name) {
            ("github-tags", _) => {
                // The validated tag span immediately follows the literal '@'.
                // A nested step path is not itself a reusable workflow.
                let reference = content[..span.start]
                    .strip_suffix('@')
                    .and_then(|s| s.rsplit([' ', '\'', '"']).next())
                    .unwrap_or_default();
                let path = reference
                    .strip_prefix(name)
                    .and_then(|s| s.strip_prefix("/.github/workflows/"));
                if path.is_some_and(|s| {
                    !s.contains('/')
                        && [".yml", ".yaml"]
                            .iter()
                            .any(|ext| s.len() > ext.len() && s.ends_with(ext))
                }) {
                    "workflow"
                } else {
                    "action"
                }
            }
            ("github-runners", _) => "github-runner",
            ("npm", "pnpm")
            | (
                "github-releases",
                "actions/node-versions" | "actions/go-versions" | "actions/python-versions",
            ) => "uses-with",
            // A Docker identity alone cannot distinguish a job container,
            // service, Docker action or docker:// step.
            _ => return,
        };
        items.push(Occurrence {
            source: source.into(),
            name: name.into(),
            current: current.into(),
            kind,
        });
    })?;
    items.sort_unstable_by(|a, b| a.key().cmp(&b.key()));
    Ok(items)
}
