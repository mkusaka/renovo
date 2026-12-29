//! Lazy source-backed declarations outside the npm range policy.
use crate::Dependency;
use std::collections::{BTreeMap, btree_map::Entry};

#[derive(Default)]
pub(crate) struct Index<'a>(BTreeMap<&'a str, Vec<Occurrence<'a>>>);

pub(super) struct Occurrence<'a> {
    pub(super) source: &'static str,
    pub(super) name: String,
    pub(super) current: &'a str,
    pub(super) kind: Option<&'static str>,
    pub(super) alias: Option<String>,
}

impl Occurrence<'_> {
    pub(super) fn key(&self) -> (&str, &str, &str) {
        (self.source, &self.name, self.current)
    }
}

impl<'a> Index<'a> {
    pub(crate) fn alias(&self, dep: &Dependency) -> Option<&str> {
        let items = self.0.get(dep.file.as_str())?;
        let key = (
            dep.datasource.as_str(),
            dep.name.as_str(),
            dep.current.as_str(),
        );
        let position = items.binary_search_by(|item| item.key().cmp(&key)).ok()?;
        items[position].alias.as_deref()
    }

    pub(crate) fn lookup(
        &mut self,
        dep: &'a Dependency,
        files: Option<&'a BTreeMap<String, String>>,
    ) -> Result<&'static str, String> {
        if (dep.manager == "cargo") != (dep.datasource == "crate") {
            return Err("unsupported declaration datasource".into());
        }
        let index = match self.0.entry(&dep.file) {
            Entry::Occupied(found) => found.into_mut(),
            Entry::Vacant(slot) => {
                let content = files
                    .and_then(|all| all.get(&dep.file))
                    .ok_or("dependency type requires the original file")?;
                slot.insert(match dep.manager.as_str() {
                    "github-actions" => super::actions_types::scan(&dep.file, content)?,
                    "cargo" if dep.file.rsplit('/').next() == Some("Cargo.toml") => cargo(content)?,
                    _ => return Err("unsupported declaration scope".into()),
                })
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
            .ok_or("dependency type unavailable for this declaration")?;
        if matches.any(|item| dep.manager == "cargo" || item.kind != first.kind) {
            return Err("ambiguous dependency type".into());
        }
        first
            .kind
            .ok_or_else(|| "unsupported declaration type".into())
    }
}

fn cargo(content: &str) -> Result<Vec<Occurrence<'_>>, String> {
    let mut items = Vec::new();
    super::walk_cargo(content, |name, alias, kind, span| {
        items.push(Occurrence {
            source: "crate",
            name: name.into(),
            current: &content[span],
            kind,
            alias: alias.map(str::to_owned),
        });
    })?;
    items.sort_unstable_by(|a, b| a.key().cmp(&b.key()));
    Ok(items)
}
