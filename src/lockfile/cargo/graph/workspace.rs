//! Virtual root with explicit directories and inherited registry dependencies.
use super::{Files, Graph, MANIFEST, SECTIONS, declarations, field, parse, valid, version};
use std::collections::{BTreeMap, BTreeSet};
use toml_edit::{Item, Table};

pub(super) type Roots = BTreeMap<String, (String, BTreeSet<String>)>;

fn edition(value: &str) -> Option<()> {
    matches!(value, "2015" | "2018" | "2021" | "2024").then_some(())
}

fn package_field<'a>(item: &'a Item, defaults: Option<&'a Table>, key: &str) -> Option<&'a str> {
    if let Some(value) = item.as_str() {
        return Some(value);
    }
    let inheritance = item.as_table_like()?;
    if inheritance.len() != 1 || !inheritance.get("workspace")?.as_bool()? {
        return None;
    }
    field(defaults?, key).ok()
}

// Target sections contribute lock edges on every host. Recognize a small
// literal grammar without interpreting cfg expressions or running rustc.
fn target_key(key: &str) -> bool {
    if matches!(key, "cfg(unix)" | "cfg(windows)") {
        return true;
    }
    for prefix in ["cfg(target_os = \"", "cfg(target_arch = \""] {
        if let Some(value) = key.strip_prefix(prefix).and_then(|v| v.strip_suffix("\")")) {
            return valid(value);
        }
    }
    key.len() <= 128 && (3..=5).contains(&key.split('-').count()) && key.split('-').all(valid)
}

fn inherited(
    parent: &Table,
    target: bool,
    graph: &mut Graph<'_>,
    edges: &mut BTreeSet<String>,
    used: &mut BTreeSet<String>,
    remaining: &mut usize,
) -> Option<()> {
    if target && (parent.is_empty() || parent.iter().any(|(k, _)| !SECTIONS.contains(&k))) {
        return None;
    }
    for section in SECTIONS {
        let Some(deps) = parent.get(section) else {
            continue;
        };
        for (dep, spec) in deps.as_table()?.iter() {
            *remaining = remaining.checked_sub(1)?;
            let fields = spec.as_table_like()?;
            if !fields.get("workspace")?.as_bool()?
                || !graph.direct.contains_key(dep)
                || !edges.insert(dep.to_owned())
            {
                return None;
            }
            for (key, value) in fields.iter() {
                match key {
                    "workspace" => continue,
                    "features" => {
                        let items = value.as_array()?;
                        if !(1..=128).contains(&items.len()) {
                            return None;
                        }
                        let mut seen = BTreeSet::new();
                        for feature in items {
                            let name = feature.as_str()?;
                            if !valid(name) || !seen.insert(name) {
                                return None;
                            }
                        }
                    }
                    "optional" if section == "dependencies" => {
                        graph.report.optional += usize::from(value.as_bool()?);
                    }
                    _ => return None,
                }
                graph.inherited_options = true;
            }
            graph.report.target_specific += usize::from(target);
            graph.report.development += usize::from(section == "dev-dependencies");
            used.insert(dep.to_owned());
        }
    }
    Some(())
}

pub(super) fn members(manifest: &Table, files: &Files, graph: &mut Graph<'_>) -> Option<Roots> {
    if manifest.len() != 1 || !(3..=66).contains(&files.len()) {
        return None;
    }
    let ws = manifest.get("workspace")?.as_table()?;
    if ws
        .iter()
        .any(|(k, _)| !matches!(k, "resolver" | "members" | "dependencies" | "package"))
        || !matches!(ws.get("resolver")?.as_str()?, "2" | "3")
    {
        return None;
    }
    let defaults = if let Some(item) = ws.get("package") {
        let fields = item.as_table()?;
        if fields.is_empty() {
            return None;
        }
        for (key, value) in fields.iter() {
            match key {
                "version" => {
                    version(value.as_str()?).ok()?;
                }
                "edition" => edition(value.as_str()?)?,
                _ => return None,
            }
        }
        Some(fields)
    } else {
        None
    };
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
    let mut remaining = 65536usize;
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
            .any(|(k, _)| !matches!(k, "package" | "target") && !SECTIONS.contains(&k))
        {
            return None;
        }
        let package = doc.get("package")?.as_table()?;
        let name = field(package, "name").ok()?;
        let v = package_field(package.get("version")?, defaults, "version")?;
        if let Some(item) = package.get("edition") {
            edition(package_field(item, defaults, "edition")?)?;
        }
        if package.iter().any(|(key, value)| {
            !matches!(key, "version" | "edition") && value.get("workspace").is_some()
        }) {
            return None;
        }
        version(v).ok()?;
        if !valid(name) || package.contains_key("workspace") || graph.direct.contains_key(name) {
            return None;
        }
        let mut edges = BTreeSet::new();
        inherited(
            doc.as_table(),
            false,
            graph,
            &mut edges,
            &mut used,
            &mut remaining,
        )?;
        if let Some(item) = doc.get("target") {
            let targets = item.as_table()?;
            if !(1..=128).contains(&targets.len()) {
                return None;
            }
            for (key, fields) in targets.iter() {
                if !target_key(key) {
                    return None;
                }
                inherited(
                    fields.as_table()?,
                    true,
                    graph,
                    &mut edges,
                    &mut used,
                    &mut remaining,
                )?;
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
