//! Virtual root with explicit directories and inherited registry dependencies.
use super::{Files, Graph, MANIFEST, SECTIONS, declarations, field, parse, valid, version};
use std::collections::{BTreeMap, BTreeSet};
use toml_edit::Table;

pub(super) type Roots = BTreeMap<String, (String, BTreeSet<String>)>;

pub(super) fn members(manifest: &Table, files: &Files, graph: &mut Graph<'_>) -> Option<Roots> {
    if manifest.len() != 1 || !(3..=66).contains(&files.len()) {
        return None;
    }
    let ws = manifest.get("workspace")?.as_table()?;
    if ws
        .iter()
        .any(|(k, _)| !matches!(k, "resolver" | "members" | "dependencies"))
        || !matches!(ws.get("resolver")?.as_str()?, "2" | "3")
    {
        return None;
    }
    declarations(ws, false, graph)?;
    if graph.direct.is_empty() || graph.report.optional > 0 {
        return None;
    }
    let list = ws.get("members")?.as_array()?;
    if list.len() + 2 != files.len() {
        return None;
    }
    let mut roots = Roots::new();
    let mut paths = BTreeSet::new();
    let mut used = BTreeSet::new();
    for member in list {
        let dir = member.as_str()?;
        if dir.len() > 256
            || !dir
                .split('/')
                .all(|s| valid(s) && s.as_bytes()[0].is_ascii_alphanumeric())
            || !paths.insert(dir.to_ascii_lowercase())
        {
            return None;
        }
        let path = format!("{dir}/{MANIFEST}");
        let source = files.get(&path)?;
        if source.len() > 256 * 1024 {
            return None;
        }
        let doc = parse(source).ok()?;
        if doc
            .iter()
            .any(|(k, _)| k != "package" && !SECTIONS.contains(&k))
        {
            return None;
        }
        let package = doc.get("package")?.as_table()?;
        let name = field(package, "name").ok()?;
        let v = field(package, "version").ok()?;
        version(v).ok()?;
        if !valid(name) || package.contains_key("workspace") || graph.direct.contains_key(name) {
            return None;
        }
        let mut edges = BTreeSet::new();
        for section in SECTIONS {
            let Some(deps) = doc.get(section) else {
                continue;
            };
            for (dep, spec) in deps.as_table()?.iter() {
                let fields = spec.as_table_like()?;
                if fields.len() != 1
                    || !fields.get("workspace")?.as_bool()?
                    || !graph.direct.contains_key(dep)
                    || !edges.insert(dep.to_owned())
                {
                    return None;
                }
                used.insert(dep.to_owned());
            }
        }
        if edges.is_empty()
            || roots
                .insert(name.to_owned(), (v.to_owned(), edges))
                .is_some()
        {
            return None;
        }
    }
    if used.len() != graph.direct.len()
        || paths
            .iter()
            .any(|p| p.match_indices('/').any(|(i, _)| paths.contains(&p[..i])))
    {
        return None;
    }
    Some(roots)
}
